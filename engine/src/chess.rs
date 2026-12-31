//! Plays a whole game of chess: the rules, the Mac's own engine for the moves, and two ways to see a board.
//! One model call starts it. Thinking every move out from a picture took eight seconds and lost the game.
use super::{wait_for_feedback, Runtime, Turn};
use crate::Result;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[path = "stockfish.rs"]
mod stockfish;
#[path = "uci.rs"]
mod uci;

const ENGINE: &str = "/System/Applications/Chess.app/Contents/Resources/sjeng.ChessEngine";
const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR";
/// No answer for this long, and the planner looks at what is on screen.
const PATIENCE: Duration = Duration::from_secs(20);
const MOST_MOVES: usize = 150;

/// Squares count from a8 to h1, as a board is read.
#[derive(Clone, PartialEq, Debug)]
struct Board { cells: [u8; 64], white: bool, castle: [bool; 4], passing: Option<usize> }
#[derive(Clone, Copy, PartialEq, Debug)]
struct Move { from: usize, to: usize }

fn name(square: usize) -> String { format!("{}{}", (b'a' + (square % 8) as u8) as char, 8 - square / 8) }
fn square(name: &str) -> Option<usize> {
    let b = name.as_bytes();
    (b.len() >= 2 && (b'a'..=b'h').contains(&b[0]) && (b'1'..=b'8').contains(&b[1])).then(|| (b[0] - b'a') as usize + (b'8' - b[1]) as usize * 8)
}
fn ours(piece: u8, white: bool) -> bool { piece != b'.' && piece.is_ascii_uppercase() == white }

impl Board {
    /// The first field of a FEN, and the side to move.
    fn parse(placement: &str, white: bool) -> Option<Board> {
        let mut cells = [b'.'; 64];
        let rows: Vec<&str> = placement.split('/').collect();
        if rows.len() != 8 { return None; }
        for (r, row) in rows.iter().enumerate() {
            let mut c = 0;
            for p in row.bytes() {
                if (b'1'..=b'8').contains(&p) { c += (p - b'0') as usize; } else if b"KQRBNPkqrbnp.".contains(&p) && c < 8 { cells[r * 8 + c] = p; c += 1; } else { return None; }
            }
            if c != 8 { return None; }
        }
        Self::from(cells, white)
    }
    fn from(cells: [u8; 64], white: bool) -> Option<Board> {
        let count = |k: u8| cells.iter().filter(|c| **c == k).count();
        if count(b'K') != 1 || count(b'k') != 1 { return None; }
        let home = |k: usize, r: usize, king: u8, rook: u8| cells[k] == king && cells[r] == rook;
        Some(Board { cells, white, passing: None, castle: [home(60, 63, b'K', b'R'), home(60, 56, b'K', b'R'), home(4, 7, b'k', b'r'), home(4, 0, b'k', b'r')] })
    }
    fn fen(&self) -> String {
        let rows: Vec<String> = self.cells.chunks(8).map(|row| {
            let (mut out, mut empty) = (String::new(), 0);
            for &p in row { if p == b'.' { empty += 1; } else { if empty > 0 { out += &empty.to_string(); empty = 0; } out.push(p as char); } }
            if empty > 0 { out += &empty.to_string(); }
            out
        }).collect();
        let rights: String = "KQkq".chars().zip(self.castle).filter(|r| r.1).map(|r| r.0).collect();
        format!("{} {} {} {} 0 1", rows.join("/"), if self.white { "w" } else { "b" }, if rights.is_empty() { "-" } else { &rights }, self.passing.map_or("-".into(), name))
    }
    /// Where the piece on `from` can go, without asking whether its own king is safe.
    fn reach(&self, from: usize) -> Vec<usize> {
        let (piece, white) = (self.cells[from], self.cells[from].is_ascii_uppercase());
        let (x, y) = ((from % 8) as i32, (from / 8) as i32);
        let mut out = vec![];
        let at = |x: i32, y: i32| ((0..8).contains(&x) && (0..8).contains(&y)).then(|| (y * 8 + x) as usize);
        let kind = piece.to_ascii_lowercase();
        if kind == b'p' {
            let step = if white { -1 } else { 1 };
            if let Some(one) = at(x, y + step).filter(|s| self.cells[*s] == b'.') {
                out.push(one);
                if y == if white { 6 } else { 1 } { out.extend(at(x, y + 2 * step).filter(|s| self.cells[*s] == b'.')); }
            }
            out.extend([x - 1, x + 1].into_iter().filter_map(|x| at(x, y + step)).filter(|s| ours(self.cells[*s], !white) || self.passing == Some(*s) && self.white == white));
            return out;
        }
        let (steps, far): (&[(i32, i32)], i32) = match kind {
            b'n' => (&[(1, 2), (2, 1), (-1, 2), (-2, 1), (1, -2), (2, -1), (-1, -2), (-2, -1)], 1),
            b'b' => (&[(1, 1), (1, -1), (-1, 1), (-1, -1)], 7),
            b'r' => (&[(1, 0), (-1, 0), (0, 1), (0, -1)], 7),
            _ => (&[(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)], if kind == b'k' { 1 } else { 7 }),
        };
        for (dx, dy) in steps {
            for n in 1..=far {
                let Some(s) = at(x + dx * n, y + dy * n) else { break };
                if !ours(self.cells[s], white) { out.push(s); }
                if self.cells[s] != b'.' { break; }
            }
        }
        out
    }
    fn struck(&self, square: usize, by_white: bool) -> bool {
        (0..64).any(|s| ours(self.cells[s], by_white) && if self.cells[s].eq_ignore_ascii_case(&b'p') {
            let ahead = if by_white { s / 8 == square / 8 + 1 } else { s / 8 + 1 == square / 8 };
            ahead && (s % 8).abs_diff(square % 8) == 1
        } else { self.reach(s).contains(&square) })
    }
    fn check(&self, white: bool) -> bool {
        self.cells.iter().position(|p| *p == if white { b'K' } else { b'k' }).is_some_and(|k| self.struck(k, !white))
    }
    fn play(&self, m: Move) -> Board {
        let mut next = self.clone();
        let piece = self.cells[m.from];
        next.cells[m.to] = piece;
        next.cells[m.from] = b'.';
        next.passing = None;
        match piece {
            b'P' | b'p' => {
                if self.passing == Some(m.to) && m.from % 8 != m.to % 8 { next.cells[m.from / 8 * 8 + m.to % 8] = b'.'; }
                if m.from.abs_diff(m.to) == 16 { next.passing = Some((m.from + m.to) / 2); }
                if m.to < 8 { next.cells[m.to] = b'Q'; }
                if m.to > 55 { next.cells[m.to] = b'q'; }
            }
            b'K' | b'k' if m.from.abs_diff(m.to) == 2 => {
                let (rook, beside) = if m.to > m.from { (m.from + 3, m.from + 1) } else { (m.from - 4, m.from - 1) };
                next.cells[beside] = self.cells[rook];
                next.cells[rook] = b'.';
            }
            _ => {}
        }
        for (right, squares) in [[60, 63], [60, 56], [4, 7], [4, 0]].iter().enumerate() { if squares.contains(&m.from) || squares.contains(&m.to) { next.castle[right] = false; } }
        next.white = !self.white;
        next
    }
    fn legal(&self) -> Vec<Move> {
        let mut all: Vec<Move> = (0..64).filter(|s| ours(self.cells[*s], self.white)).flat_map(|from| self.reach(from).into_iter().map(move |to| Move { from, to })).collect();
        let king = if self.white { 60 } else { 4 };
        for (side, right) in [(1i32, if self.white { 0 } else { 2 }), (-1, if self.white { 1 } else { 3 })] {
            let way: Vec<usize> = (1..if side > 0 { 3 } else { 4 }).map(|n| (king as i32 + side * n) as usize).collect();
            if self.castle[right] && way.iter().all(|s| self.cells[*s] == b'.') && !self.check(self.white) && !self.struck(way[0], !self.white) { all.push(Move { from: king, to: way[1] }); }
        }
        all.retain(|m| !self.play(*m).check(self.white));
        all
    }
    /// How it ended, if it did, for the side that plays `white`.
    fn over(&self, white: bool) -> Option<&'static str> {
        if self.legal().is_empty() {
            return Some(match (self.check(self.white), self.white == white) { (false, _) => "a draw by stalemate", (true, true) => "checkmate, they lost", (true, false) => "checkmate, they won" });
        }
        let left: Vec<u8> = self.cells.iter().map(u8::to_ascii_lowercase).filter(|p| !matches!(p, b'.' | b'k')).collect();
        (left.is_empty() || left.len() == 1 && matches!(left[0], b'n' | b'b')).then_some("a draw, nobody can win any more")
    }
}

/// The move of the engine inside the Mac's own Chess app, after most of a second.
fn best(board: &Board) -> Result<Move> {
    let legal = board.legal();
    // What is taken, as a last resort: a legal move is always better than standing still.
    let plain = || legal.iter().copied().max_by_key(|m| b".pnbrq".iter().position(|p| *p == board.cells[m.to].to_ascii_lowercase()).unwrap_or(0)).ok_or_else(|| "there is no move left".to_owned());
    mac_move(board)?.filter(|m| legal.contains(m)).map_or_else(plain, Ok)
}

fn mac_move(board: &Board) -> Result<Option<Move>> {
    // It leaves its learning files wherever it runs.
    let Ok(mut engine) = Command::new(ENGINE).current_dir(std::env::temp_dir()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return Ok(None) };
    let mut input = engine.stdin.take().ok_or("no chess engine")?;
    let output = engine.stdout.take().ok_or("no chess engine")?;
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || for line in BufReader::new(output).lines().map_while(std::result::Result::ok) {
        if let Some(m) = line.strip_prefix("move ") { let _ = tell.send(m.trim().to_owned()); }
    });
    let _ = write!(input, "xboard\nnew\nsetboard {}\nst 3\ngo\n", board.fen());
    let _ = input.flush();
    // It holds its answer back until it is told to quit, and then gives the best move so far.
    std::thread::sleep(Duration::from_millis(700));
    let _ = input.write_all(b"quit\n");
    let _ = input.flush();
    let said = told.recv_timeout(Duration::from_secs(2));
    let _ = engine.kill();
    let _ = engine.wait();
    Ok(said.ok().and_then(|m| Some(Move { from: square(&m)?, to: square(m.get(2..)?)? })))
}

/// A board whose squares have names, like the Mac's own: "white pawn, e2" and "e4". With what presses each.
fn named(view: &Value) -> Option<([u8; 64], HashMap<usize, Value>)> {
    let (mut cells, mut keys) = ([b'.'; 64], HashMap::new());
    for control in view["controls"].as_array()? {
        let Some(label) = control["label"].as_str() else { continue };
        let (piece, place) = label.rsplit_once(", ").unwrap_or(("", label));
        let Some(at) = square(place).filter(|_| place.len() == 2) else { continue };
        if let Some((color, kind)) = piece.split_once(' ') {
            let letter = match kind { "pawn" => b'p', "knight" => b'n', "bishop" => b'b', "rook" => b'r', "queen" => b'q', "king" => b'k', _ => continue };
            cells[at] = if color == "white" { letter.to_ascii_uppercase() } else { letter };
        }
        keys.insert(at, control["key"].clone());
    }
    (keys.len() == 64).then_some((cells, keys))
}

fn pixels(encoded: &str) -> Option<(usize, usize, Vec<u8>)> {
    let mut decoder = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(STANDARD.decode(encoded).ok()?));
    let rgb = decoder.decode().ok()?;
    let info = decoder.info()?;
    let (w, h) = (usize::from(info.width), usize::from(info.height));
    (rgb.len() == 3 * w * h).then_some((w, h, rgb))
}
/// Eight stretches of one length in a line, light, dark, light, dark: where the first begins and how long one is.
fn stripes(line: &[[i32; 3]]) -> Vec<(i32, i32)> {
    let apart = |a: [i32; 3], b: [i32; 3]| (0..3).map(|c| (a[c] - b[c]).abs()).sum::<i32>();
    let mut runs: Vec<(usize, usize, [i32; 3])> = vec![];
    for (n, p) in line.iter().enumerate() {
        // Compression blurs the edge between two squares over a few pixels.
        match runs.last_mut() { Some(run) if apart(run.2, *p) < 48 => run.1 = n + 1, _ => runs.push((n, n + 1, *p)) }
    }
    runs.retain(|r| r.1 - r.0 > 12);
    runs.windows(8).filter_map(|r| {
        let long = (r[7].1 - r[0].0) as f64 / 8.;
        let even = r.iter().enumerate().all(|(n, run)| ((run.0 - r[0].0) as f64 - long * n as f64).abs() < long * 0.12 && (run.1 - run.0) as f64 > long * 0.8);
        let colors = (2..8).all(|n| apart(r[n].2, r[n - 2].2) < 40) && apart(r[0].2, r[1].2) > 60;
        (long > 24. && even && colors).then(|| (r[0].0 as i32, (long * 8.).round() as i32))
    }).collect()
}
/// Where a chess board is in a picture: the middle of its top left and of its bottom right square.
/// The planner's own numbers were half a square off, and then every click went to the wrong one.
fn find(encoded: &str, width: f64) -> Option<[f64; 4]> {
    let (w, h, rgb) = pixels(encoded)?;
    let at = |x: usize, y: usize| { let i = (y * w + x) * 3; [i32::from(rgb[i]), i32::from(rgb[i + 1]), i32::from(rgb[i + 2])] };
    let most = |all: Vec<(i32, i32)>| -> Option<(i32, i32)> {
        let near = |a: &(i32, i32), b: &(i32, i32)| (a.0 - b.0).abs() < 5 && (a.1 - b.1).abs() < 7;
        all.iter().map(|a| (all.iter().filter(|b| near(a, b)).count(), *a)).max_by_key(|f| f.0).filter(|f| f.0 > 2).map(|f| f.1)
    };
    let across = most((0..h).step_by(3).flat_map(|y| stripes(&(0..w).map(|x| at(x, y)).collect::<Vec<_>>())).collect())?;
    let down = most((0..w).step_by(3).flat_map(|x| stripes(&(0..h).map(|y| at(x, y)).collect::<Vec<_>>())).collect())?;
    if (across.1 - down.1).abs() > across.1 / 12 { return None; }
    let (scale, cell) = (width / w as f64, across.1 as f64 / 8.);
    let (x, y, tall) = (across.0 as f64, down.0 as f64, down.1 as f64 / 8.);
    Some([(x + cell / 2.) * scale, (y + tall / 2.) * scale, (x + cell * 7.5) * scale, (y + tall * 7.5) * scale])
}

/// A picture of a board, as the average colors of nine spots on every square.
struct Seen(Vec<[[i32; 3]; 9]>);
impl Seen {
    fn read(encoded: &str, width: f64, corners: [f64; 4], flipped: bool) -> Option<Seen> {
        let (w, h, rgb) = pixels(encoded).filter(|_| width >= 1.)?;
        let scale = w as f64 / width;
        let (sx, sy) = ((corners[2] - corners[0]) / 7., (corners[3] - corners[1]) / 7.);
        let mut squares = vec![[[0; 3]; 9]; 64];
        for (s, spots) in squares.iter_mut().enumerate() {
            let shown = if flipped { 63 - s } else { s };
            let (cx, cy) = (corners[0] + sx * (shown % 8) as f64, corners[1] + sy * (shown / 8) as f64);
            for (n, spot) in spots.iter_mut().enumerate() {
                let (mut sum, mut count) = ([0i32; 3], 0);
                for dy in -4..=4 { for dx in -4..=4 {
                    let x = (cx + sx * ((n % 3) as f64 - 1.) * 0.24 + sx * dx as f64 * 0.027) * scale;
                    let y = (cy + sy * ((n / 3) as f64 - 1.) * 0.24 + sy * dy as f64 * 0.027) * scale;
                    if x < 0. || y < 0. || x as usize >= w || y as usize >= h { return None; }
                    let i = (y as usize * w + x as usize) * 3;
                    for c in 0..3 { sum[c] += i32::from(rgb[i + c]); }
                    count += 1;
                } }
                *spot = sum.map(|v| v / count);
            }
        }
        Some(Seen(squares))
    }
    /// At the start of a game: whose pieces stand at the bottom. Both halves have as many dark squares, so the
    /// lighter one has the white pieces. `None` when the picture does not say.
    fn white_below(&self) -> Option<bool> {
        let light = |from: usize| (from..from + 16).map(|s| self.0[s].iter().map(|c| c.iter().sum::<i32>()).sum::<i32>()).sum::<i32>() / (16 * 9 * 3);
        let (top, bottom) = (light(0), light(48));
        ((top - bottom).abs() > 12).then_some(bottom > top)
    }
    /// Which squares look different, and how much.
    fn changed(&self, other: &Seen) -> HashMap<usize, i32> {
        self.0.iter().zip(&other.0).enumerate().filter_map(|(n, (a, b))| {
            let most = a.iter().zip(b).map(|(a, b)| (0..3).map(|c| (a[c] - b[c]).abs()).sum::<i32>()).max().unwrap_or(0);
            (most > 36).then_some((n, most))
        }).collect()
    }
}
/// The legal move that explains what changed. `mine` was lit up as the last move and may fade.
fn explained(board: &Board, changed: &HashMap<usize, i32>, mine: Option<Move>) -> Option<Move> {
    let faded = |s: &usize| mine.is_some_and(|m| m.from == *s || m.to == *s);
    let mut found: Vec<(usize, i32, Move)> = board.legal().into_iter().filter_map(|m| {
        let after = board.play(m);
        let touched: Vec<usize> = (0..64).filter(|s| after.cells[*s] != board.cells[*s]).collect();
        if !touched.iter().all(|s| changed.contains_key(s)) { return None; }
        let left = changed.keys().filter(|s| !touched.contains(s) && !faded(s)).count();
        Some((left, -touched.iter().filter(|s| !faded(s)).map(|s| changed[s]).sum::<i32>(), m))
    }).collect();
    found.sort_by_key(|f| (f.0, f.1));
    found.first().filter(|f| f.0 <= 2).map(|f| f.2)
}

impl Runtime {
    /// `chess` on a board with named squares, or `chess PLACEMENT white` on one that is only a picture. It is found
    /// there by itself. Where that fails, four numbers say where: the middle of its top left and bottom right square.
    /// Plays until the game is over.
    pub(super) fn chess(&self, id: u64, text: &str, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        turn.look = true;
        turn.controls.clear();
        let words: Vec<&str> = text.split([' ', ',']).filter(|w| !w.is_empty()).collect();
        let corners: Vec<f64> = words.iter().map_while(|w| w.parse().ok()).take(4).collect();
        let white = !words.iter().any(|w| w.eq_ignore_ascii_case("black"));
        let placement = words.iter().find(|w| w.contains('/')).copied();
        let side = words.iter().position(|w| w.contains('/')).and_then(|n| words.get(n + 1)).map_or(white, |w| match *w { "w" => true, "b" => false, _ => white });
        let found = if named(&self.page(id, turn)?).is_some() { None } else {
            let frame = self.host.native(json!({"cmd":"look","expected":turn.window,"liveOnly":false,"ocr":false}))?;
            let seen = frame["image"].as_str().and_then(|image| find(image, frame["width"].as_f64()?));
            seen.or_else(|| corners.try_into().ok())
        };
        if let Some([a, b, c, d]) = found {
            let board = Board::parse(placement.unwrap_or(START), if placement.is_some() { side } else { true }).ok_or("that is no chess position. Write its rows from the top as white sees them, like rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR, with one king each")?;
            if c - a < 100. || d - b < 100. { return Err("write the middle of the top left square, then of the bottom right square".into()); }
            // A new game: the picture knows which side is theirs. Told black with white below, it waited 20 s for a move.
            let below = if placement.is_some() { None } else {
                let frame = self.host.native(json!({"cmd":"look","expected":turn.window,"liveOnly":false,"ocr":false}))?;
                frame["image"].as_str().zip(frame["width"].as_f64()).and_then(|(image, width)| Seen::read(image, width, [a, b, c, d], false)).and_then(|s| s.white_below())
            };
            return self.chess_seen(id, [a, b, c, d], board, below.unwrap_or(white), turn, cancelled);
        }
        self.chess_named(id, white, turn, cancelled)
    }

    fn chess_engine(&self, id: u64, cancelled: &dyn Fn() -> bool) -> Result<Option<uci::Search>> {
        if cancelled() { return Err("Stopped".into()); }
        let search = uci::Search::start(&self.root, cancelled, &|message| self.emit(id, "status", message));
        if cancelled() { return Err("Stopped".into()); }
        if search.is_none() { self.emit(id, "status", "Using the Mac chess engine as fallback"); }
        Ok(search)
    }

    fn chess_named(&self, id: u64, white: bool, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let opened = Instant::now();
        let read = |turn: &mut Turn| -> Result<(Value, Option<([u8; 64], HashMap<usize, Value>)>)> { let view = self.page(id, turn)?; let seen = named(&view); Ok((view, seen)) };
        let (view, (cells, _)) = loop {
            let (view, seen) = read(turn)?;
            if let Some(seen) = seen { break (view, seen); }
            if opened.elapsed() > Duration::from_secs(3) || cancelled() { return Err("no chess board is in front. Close what covers it, start the game on this page, or write open Chess, the Mac's own, then chess".into()); }
            wait_for_feedback(Instant::now() + Duration::from_millis(150), cancelled);
        };
        let theirs = view["title"].as_str().is_some_and(|t| t.contains(if white { "(Black to Move)" } else { "(White to Move)" })) || !white && cells == Board::parse(START, true).ok_or("no start")?.cells;
        let mut board = Board::from(cells, white != theirs).ok_or("that game is already over. key cmd+n starts a new one")?;
        let mut search = self.chess_engine(id, cancelled)?;
        for moves in 0..MOST_MOVES {
            if let Some(end) = board.over(white) { return Ok(format!("finished: the game is over, {end}, after {moves} moves")); }
            if board.white == white {
                let m = uci::Search::choose(&mut search, &board, cancelled)?;
                if cancelled() { return Err("Stopped".into()); }
                let next = board.play(m);
                self.emit(id, "status", format!("Playing {} to {}", name(m.from), name(m.to)));
                let mut landed = false;
                for _ in 0..3 {
                    for s in [m.from, m.to] {
                        // A selection can replace every accessibility element on a web board.
                        // Resolve both presses against the live position, including after thinking.
                        if cancelled() { return Err("Stopped".into()); }
                        let (current, keys) = read(turn)?.1.ok_or("The board is no longer visible.")?;
                        if current != board.cells { return Err("Position changed before the move. Read the board again.".into()); }
                        self.grab(id)?;
                        let done = keys.get(&s).ok_or_else(|| "a square is gone".to_owned()).and_then(|key| self.host.native(json!({"cmd":"press","key":key})));
                        self.free(id);
                        done?;
                        wait_for_feedback(Instant::now() + Duration::from_millis(24), cancelled);
                    }
                    let sent = Instant::now();
                    while !landed && sent.elapsed() < Duration::from_secs(2) && !cancelled() {
                        if let Some((cells, _)) = read(turn)?.1 {
                            landed = cells == next.cells || (cells != board.cells && next.legal().iter().any(|reply| next.play(*reply).cells == cells));
                        }
                        if !landed { wait_for_feedback(Instant::now() + Duration::from_millis(25), cancelled); }
                    }
                    if landed || cancelled() { break; }
                }
                if cancelled() { return Err("Stopped".into()); }
                if !landed { return Err(format!("{}{} was not taken by the board. Look at what is in the way", name(m.from), name(m.to))); }
                board = next;
            } else {
                let (waiting, legal) = (Instant::now(), board.legal());
                board = loop {
                    // Its title stops saying whose move it is when the game is over.
                    let (now, position) = read(turn)?;
                    let seen = &view["title"];
                    if let (Some(then), Some(now)) = (seen.as_str(), now["title"].as_str()) {
                        if then.contains(" to Move)") && !now.contains(" to Move)") && !now.is_empty() && now.contains('(') { return Ok(format!("finished: the game is over, {now}")); }
                    }
                    if cancelled() { return Err("Stopped".into()); }
                    if let Some((cells, _)) = position {
                        if let Some(m) = legal.iter().find(|m| board.play(**m).cells == cells) { break board.play(*m); }
                        // They made it into something else than a queen, or took a move back.
                        if cells != board.cells && waiting.elapsed() > Duration::from_secs(6) { break Board::from(cells, white).ok_or("the board changed, look at it")?; }
                    }
                    if waiting.elapsed() > PATIENCE * 3 { return Ok("not finished: the other side has not moved for a minute. Look, then write chess again to go on".into()); }
                    wait_for_feedback(Instant::now() + Duration::from_millis(if waiting.elapsed().as_secs() < 1 { 25 } else { 100 }), cancelled);
                };
            }
        }
        Ok("not finished: a very long game. Write chess again to go on".into())
    }

    fn chess_seen(&self, id: u64, at: [f64; 4], mut board: Board, white: bool, turn: &mut Turn, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let window = turn.window;
        let see = || -> Result<Seen> {
            let frame = self.host.native(json!({"cmd":"look","expected":window,"liveOnly":false,"ocr":false}))?;
            Seen::read(frame["image"].as_str().ok_or("no picture of the board")?, frame["width"].as_f64().unwrap_or(0.), at, !white).ok_or_else(|| "the board is not where those numbers say. Look again".into())
        };
        // A frame that two pictures agree on: nothing slides any more.
        let rest = || -> Result<Seen> {
            let mut last = see()?;
            for _ in 0..20 {
                wait_for_feedback(Instant::now() + Duration::from_millis(48), cancelled);
                if cancelled() { return Err("Stopped".into()); }
                let next = see()?;
                if next.changed(&last).is_empty() { return Ok(next); }
                last = next;
            }
            Err("The board is still moving. Wait for a stable position.".into())
        };
        let point = |s: usize| { let s = if white { s } else { 63 - s }; (at[0] + (at[2] - at[0]) / 7. * (s % 8) as f64, at[1] + (at[3] - at[1]) / 7. * (s / 8) as f64) };
        let mut search = self.chess_engine(id, cancelled)?;
        let mut still = rest()?;
        let mut mine = None;
        // What the page says while the other side thinks. A line that was never there, and stays, is news: they resigned.
        let mut usual = std::collections::HashSet::<String>::new();
        for moves in 0..MOST_MOVES {
            if let Some(end) = board.over(white) { return Ok(format!("finished: the game is over, {end}, after {moves} moves")); }
            if board.white == white {
                let m = uci::Search::choose(&mut search, &board, cancelled)?;
                let next = board.play(m);
                self.emit(id, "status", format!("Playing {} to {}", name(m.from), name(m.to)));
                for s in [m.from, m.to] {
                    if cancelled() { return Err("Stopped".into()); }
                    self.grab(id)?;
                    let (x, y) = point(s);
                    let done = self.host.native(json!({"cmd":"act","verb":"click","at":[x.round(), y.round()],"text":"","expected":window}));
                    self.free(id);
                    done?;
                    wait_for_feedback(Instant::now() + Duration::from_millis(40), cancelled);
                }
                let before = still;
                wait_for_feedback(Instant::now() + Duration::from_millis(48), cancelled);
                still = see()?;
                let changed = before.changed(&still);
                if !changed.contains_key(&m.from) || !changed.contains_key(&m.to) {
                    still = rest()?;
                    let changed = before.changed(&still);
                    if !changed.contains_key(&m.from) || !changed.contains_key(&m.to) {
                        return Err(format!("{}{} was not taken by the board. By what Flash played the position is {}. Look at the picture, and write chess again with what is really there", name(m.from), name(m.to), board.fen()));
                    }
                }
                board = next;
                mine = Some(m);
                // Its answer may already be in that picture: then the last calm one is what to compare with.
                if let Some(answer) = explained(&board, &still.changed(&before).into_iter().filter(|(s, _)| *s != m.from && *s != m.to).collect(), None).filter(|_| changed.len() > 3) {
                    still = rest()?;
                    board = board.play(answer);
                    mine = None;
                }
            } else {
                let waiting = Instant::now();
                usual.extend(super::plan::notes(&self.page(id, turn)?));
                let mut news: Option<(Vec<String>, Instant)> = None;
                loop {
                    if cancelled() { return Err("Stopped".into()); }
                    wait_for_feedback(Instant::now() + Duration::from_millis(if waiting.elapsed().as_secs() < 1 { 42 } else { 100 }), cancelled);
                    if moves > 0 && waiting.elapsed() > Duration::from_millis(1500) {
                        let fresh: Vec<String> = super::plan::notes(&self.page(id, turn)?).into_iter().filter(|n| !usual.contains(n)).collect();
                        match &news {
                            Some((then, since)) if *then == fresh => if !fresh.is_empty() && since.elapsed() > Duration::from_millis(1000) {
                                return Ok(format!("no answer on the board any more, and the page now says: {}. If that ends the game, it is over. Else go on with chess and the position {}", fresh.join(" | "), board.fen()));
                            },
                            _ => news = Some((fresh, Instant::now())),
                        }
                    }
                    let now = see()?;
                    if !now.changed(&still).is_empty() {
                        let now = rest()?;
                        if let Some(m) = explained(&board, &now.changed(&still), mine) {
                            board = board.play(m);
                            still = now;
                            mine = None;
                            break;
                        }
                    }
                    // Nothing moves any more: it may have resigned, or a box covers the board.
                    if waiting.elapsed() > if moves > 1 { PATIENCE / 2 } else { PATIENCE } {
                        return Ok(format!("not finished: no answer on the board. If the page says the game is over, it is. Else go on with chess and the position {}", board.fen()));
                    }
                }
            }
        }
        Ok(format!("not finished: a very long game. Go on with chess and {}", board.fen()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn count(board: &Board, deep: usize) -> usize {
        if deep == 0 { return 1; }
        board.legal().into_iter().map(|m| count(&board.play(m), deep - 1)).sum()
    }
    #[test]
    fn the_rules_are_the_rules() {
        let start = Board::parse(START, true).unwrap();
        assert_eq!([count(&start, 1), count(&start, 2), count(&start, 3)], [20, 400, 8902]);
        // The usual position for finding mistakes in castling, pins and taking in passing.
        let hard = Board::parse("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R", true).unwrap();
        assert_eq!([count(&hard, 1), count(&hard, 2)], [48, 2039]);
        let passing = Board::parse("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8", true).unwrap();
        assert_eq!([count(&passing, 1), count(&passing, 2), count(&passing, 3)], [14, 191, 2812]);
        assert_eq!(start.fen(), format!("{START} w KQkq - 0 1"));
        let mate = Board::parse("rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR", true).unwrap();
        assert_eq!((mate.over(true), mate.over(false)), (Some("checkmate, they lost"), Some("checkmate, they won")));
    }
    #[test]
    fn a_move_is_known_by_the_squares_that_changed() {
        let board = Board::parse("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR", false).unwrap();
        let seen = |list: &[&str]| list.iter().map(|s| (square(s).unwrap(), 200)).collect::<HashMap<_, _>>();
        let mine = Some(Move { from: square("e2").unwrap(), to: square("e4").unwrap() });
        // The light on the last move goes out as the answer lights up.
        assert_eq!(explained(&board, &seen(&["e7", "e5", "e2", "e4"]), mine), Some(Move { from: square("e7").unwrap(), to: square("e5").unwrap() }));
        assert_eq!(explained(&board, &seen(&["e2", "e4"]), mine), None);
        // A box over the whole board is no move.
        assert_eq!(explained(&board, &(0..64).map(|s| (s, 200)).collect(), mine), None);
    }
    /// FLASH_BOARD is a JPEG of a real site.
    #[test]
    #[ignore = "needs FLASH_BOARD, a JPEG with a chess board in it"]
    fn a_real_board_is_found() {
        let bytes = std::fs::read(std::env::var("FLASH_BOARD").unwrap()).unwrap();
        let began = Instant::now();
        println!("board at {:?} in {:?}", find(&STANDARD.encode(bytes), std::env::var("FLASH_WIDE").unwrap().parse().unwrap()), began.elapsed());
    }
    #[test]
    fn named_squares_are_a_board() {
        let start = Board::parse(START, true).unwrap();
        let controls: Vec<Value> = (0..64).map(|s| { let kind = match start.cells[s].to_ascii_lowercase() { b'p' => "pawn", b'n' => "knight", b'b' => "bishop", b'r' => "rook", b'q' => "queen", _ => "king" };
            json!({"key": s.to_string(), "label": if start.cells[s] == b'.' { name(s) } else { format!("{} {kind}, {}", if start.cells[s].is_ascii_uppercase() { "white" } else { "black" }, name(s)) }}) }).collect();
        let (cells, keys) = named(&json!({"controls": controls})).unwrap();
        assert_eq!((cells, keys[&52].as_str()), (start.cells, Some("52")));
        assert!(named(&json!({"controls": [{"key": "1", "label": "e4"}]})).is_none());
    }
    #[test]
    fn the_macs_engine_mates_in_one() {
        if !std::path::Path::new(ENGINE).exists() { return; }
        let board = Board::parse("6k1/5ppp/8/8/8/8/5PPP/R5K1", true).unwrap();
        assert_eq!(best(&board).unwrap(), Move { from: square("a1").unwrap(), to: square("a8").unwrap() });
        // The last resort would take the guarded pawn with the queen here, or play a knight first.
        let taken = best(&Board::parse("rnbqkbnr/ppp2ppp/3p4/4p2Q/4P3/8/PPPP1PPP/RNB1KBNR", true).unwrap()).unwrap();
        assert!(!["e5", "f7", "h7"].contains(&name(taken.to).as_str()), "{}{}", name(taken.from), name(taken.to));
        // Opening book choices vary. Require an actual engine reply, excluding fallback moves.
        let start = Board::parse(START, true).unwrap();
        let opening = mac_move(&start).unwrap().expect("missing engine reply");
        assert!(start.legal().contains(&opening));
    }
}
