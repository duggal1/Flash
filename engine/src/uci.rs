//! One local UCI process per board. Never trust a move until locally validated.
use super::{square, Board, Move};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

pub(super) struct Search {
    engine: Child,
    lines: mpsc::Receiver<String>,
}
impl Drop for Search {
    fn drop(&mut self) {
        let _ = self.engine.kill();
        let _ = self.engine.wait();
    }
}
impl Search {
    pub(super) fn start(
        root: &std::path::Path,
        cancelled: &dyn Fn() -> bool,
        status: &dyn Fn(&str),
    ) -> Option<Self> {
        let (cmd, lite) = if let Some(path) = std::env::var_os("FLASH_UCI_ENGINE") {
            let path = std::path::PathBuf::from(path);
            if !path.is_absolute() || !path.is_file() {
                return None;
            }
            (Command::new(path), false)
        } else {
            status("Preparing Stockfish 19 Lite");
            (super::stockfish::command(root, cancelled)?, true)
        };
        let search = Self::launch(cmd, lite, cancelled)?;
        status(if lite {
            "Playing with Stockfish 19 Lite"
        } else {
            "Playing with the configured chess engine"
        });
        Some(search)
    }
    fn launch(mut command: Command, lite: bool, cancelled: &dyn Fn() -> bool) -> Option<Self> {
        if cancelled() {
            return None;
        }
        let mut engine = command
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let output = engine.stdout.take()?;
        let (tx, lines) = mpsc::sync_channel(16);
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if (line == "uciok" || line == "readyok" || line.starts_with("bestmove "))
                    && tx.send(line).is_err()
                {
                    break;
                }
            }
        });
        let mut search = Self { engine, lines };
        search.command("uci", "uciok", cancelled)?;
        if lite {
            search.command("setoption name Threads value 1\nsetoption name UCI_LimitStrength value false\nsetoption name Skill Level value 20\nisready","readyok",cancelled)?;
        }
        search.command("ucinewgame\nisready", "readyok", cancelled)?;
        Some(search)
    }
    fn command(
        &mut self,
        text: &str,
        expect: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Option<String> {
        let input = self.engine.stdin.as_mut()?;
        writeln!(input, "{text}").ok()?;
        input.flush().ok()?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(4) && !cancelled() {
            match self.lines.recv_timeout(Duration::from_millis(20)) {
                Ok(line) if line.starts_with(expect) => return Some(line),
                Ok(_) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                _ => {}
            }
        }
        None
    }
    pub(super) fn choose(
        search: &mut Option<Self>,
        board: &Board,
        cancelled: &dyn Fn() -> bool,
    ) -> crate::Result<Move> {
        if cancelled() {
            return Err("Stopped".into());
        }
        if let Some(s) = search {
            let cmd = format!("position fen {}\ngo movetime 100", board.fen());
            let reply = s.command(&cmd, "bestmove ", cancelled);
            if cancelled() {
                return Err("Stopped".into());
            }
            if let Some(m) = reply.and_then(|line| validated_move(board, &line)) {
                return Ok(m);
            }
            return Err("Chess engine failed to return a legal move. Board left untouched.".into());
        }
        super::best(board)
    }
}

fn validated_move(board: &Board, line: &str) -> Option<Move> {
    let token = line.strip_prefix("bestmove ")?.split_whitespace().next()?;
    let m = Move {
        from: square(token.get(..2)?)?,
        to: square(token.get(2..4)?)?,
    };
    let promotes = board.cells[m.from].eq_ignore_ascii_case(&b'p') && (m.to < 8 || m.to >= 56);
    if token.get(4..)? != if promotes { "q" } else { "" } {
        return None;
    }
    board.legal().contains(&m).then_some(m)
}

#[test]
fn reject_malformed_illegal_and_stale_bestmoves() {
    let start = Board::parse(super::START, true).unwrap();
    for cmd in [
        "bestmove e2e4q",
        "bestmove e2e5",
        "bestmove e7e5",
        "bestmove 0000",
        "bestmove (none)",
        "bestmove 😀",
        "info e2e4",
        "bestmove i3a5",
    ] {
        assert_eq!(validated_move(&start, cmd), None);
    }
    assert!(validated_move(&start, "bestmove e2e4 ponder e7e5").is_some());
    let end = Board::parse("7k/P7/8/8/8/8/8/7K", true).unwrap();
    assert!(validated_move(&end, "bestmove a7a8q").is_some());
    assert!(validated_move(&end, "bestmove a7a8").is_none());
}
