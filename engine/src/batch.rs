//! One reservation for the whole request. Only the coordinator releases a
//! dependent goal. Workers never wait for another worker while holding input.
use super::*;

fn dependencies(n: usize, rows: Vec<Vec<usize>>) -> Result<Vec<Vec<usize>>> {
    let mut needs = vec![vec![]; n];
    for row in rows {
        let Some((&index, parents)) = row.split_first() else {
            return Err("Missing goal".into());
        };
        if index == 0 || index > n || parents.is_empty() || !needs[index - 1].is_empty() {
            return Err("Invalid or repeated dependency".into());
        }
        for &parent in parents {
            if parent == 0 || parent >= index || needs[index - 1].contains(&(parent - 1)) {
                return Err("Invalid or cyclic dependency".into());
            }
            needs[index - 1].push(parent - 1);
        }
    }
    Ok(needs)
}

struct Group {
    workers: Vec<(u64, Arc<AtomicBool>)>,
    started: bool,
    left: usize,
    failed: bool,
    replies: Vec<String>,
    lane: Option<String>,
}

impl Runtime {
    pub(super) fn launch_group(self: &Arc<Self>, items: Vec<(String, String)>) -> Result<()> {
        let ids: Vec<_> = items.iter().map(|_| self.id()).collect();
        let flags = {
            let _gate = self.dispatch.lock().unwrap();
            self.jobs.reserve(&ids)?
        };
        let group = self.id();
        for ((kind, value), (id, flag)) in items.into_iter().zip(ids.into_iter().zip(flags)) {
            self.emit(
                id,
                "begin",
                json!({"mode":"control","goal":format!("Open {value}"),"group":group}),
            );
            let app = self.clone();
            let task = thread::Builder::new()
                .name(format!("open-{id}"))
                .spawn(move || {
                    // AppKit serializes the short launch requests. The applications
                    // initialize concurrently and no worker owns the keyboard.
                    let result = app.direct_action(id, &flag, &kind, &value);
                    app.complete(id, &flag, result);
                });
            if let Err(error) = task {
                self.jobs.finish(id);
                self.emit(id, "error", error.to_string());
            }
        }
        Ok(())
    }

    pub(super) fn coordinate(
        self: &Arc<Self>,
        id: u64,
        children: Vec<(Request, String)>,
        order: Vec<Vec<usize>>,
        stop: &AtomicBool,
    ) -> Result<String> {
        let needs = dependencies(children.len(), order)?;
        let project = self.project.lock().unwrap().clone();
        let ids: Vec<_> = children
            .iter()
            .flat_map(|(r, _)| (0..r.agents).map(|_| self.id()))
            .collect();
        let flags = {
            let _gate = self.dispatch.lock().unwrap();
            if stop.load(Ordering::Acquire) {
                return Err("Stopped".into());
            }
            self.jobs.reserve(&ids)?
        };
        let mut tickets = ids.into_iter().zip(flags);
        let mut groups: Vec<_> = children
            .iter()
            .map(|(r, target)| {
                let count = usize::from(r.agents);
                let lane = matches!(r.mode, Mode::Guide | Mode::Control).then(|| {
                    match target.to_ascii_lowercase().as_str() {
                        "chrome" => "google chrome".to_string(),
                        name => name.to_owned(),
                    }
                });
                Group {
                    workers: tickets.by_ref().take(count).collect(),
                    started: false,
                    left: count,
                    failed: false,
                    replies: vec![],
                    lane,
                }
            })
            .collect();
        let (tx, rx) = mpsc::channel();
        let mut done = 0;
        while done < groups.len() {
            if stop.load(Ordering::Acquire) {
                for group in &groups {
                    for (worker, flag) in &group.workers {
                        flag.store(true, Ordering::Release);
                        if !group.started {
                            self.jobs.finish(*worker)
                        }
                    }
                }
                return Err("Stopped".into());
            }
            for (i, (r, target)) in children.iter().enumerate() {
                if groups[i].started || needs[i].iter().any(|&p| groups[p].left > 0) {
                    continue;
                }
                if let Some(lane) = &groups[i].lane {
                    if groups.iter().any(|g| {
                        g.started
                            && g.left > 0
                            && g.lane
                                .as_ref()
                                .is_some_and(|l| l == lane || l.is_empty() || lane.is_empty())
                    }) {
                        continue;
                    }
                }
                groups[i].started = true;
                let blocked = needs[i].iter().any(|&p| groups[p].failed);
                let mut request = r.clone();
                if r.mode == Mode::Chat {
                    for &p in &needs[i] {
                        request.context.extend(groups[p].replies.iter().cloned());
                    }
                    if request.context.len() > 8 {
                        request.context = vec![request.context.join("\n")];
                    }
                }
                for (agent, (child, flag)) in groups[i].workers.iter().cloned().enumerate() {
                    let app = self.clone();
                    let request = request.clone();
                    let target = target.clone();
                    let finished = tx.clone();
                    let dir = if r.mode == Mode::Code {
                        project.clone()
                    } else {
                        None
                    };
                    self.emit(child,"begin",json!({"mode":r.mode,"group":id,"agent":agent+1,"count":r.agents,"goal":r.goal}));
                    let task =
                        thread::Builder::new()
                            .name(format!("goal-{child}"))
                            .spawn(move || {
                                let result = if blocked {
                                    Err("Prerequisite did not complete. Nothing sent.".into())
                                } else if request.mode == Mode::Code && dir.is_none() {
                                    Err("Choose a project first.".into())
                                } else {
                                    request.validate().and_then(|_| {
                                        app.run(child, &request, agent, dir, &flag, &target)
                                    })
                                };
                                let complete = result.as_ref().is_ok_and(|x| x.can_continue)
                                    && !flag.load(Ordering::Acquire);
                                let reply = app
                                    .ledger
                                    .lock()
                                    .unwrap()
                                    .iter()
                                    .find(|x| x.id == child)
                                    .map(|x| x.reply.chars().take(1000).collect::<String>())
                                    .unwrap_or_default();
                                app.complete(child, &flag, result.map(|outcome| outcome.note));
                                let _ = finished.send((i, complete, reply));
                            });
                    if let Err(error) = task {
                        self.jobs.finish(child);
                        self.emit(child, "error", error.to_string());
                        let _ = tx.send((i, false, String::new()));
                    }
                }
            }
            match rx.recv_timeout(Duration::from_millis(10)) {
                Ok((index, ok, reply)) => {
                    let group = &mut groups[index];
                    group.failed |= !ok;
                    group.left -= 1;
                    if !reply.is_empty() {
                        group.replies.push(reply);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return Err("Worker channel closed".into()),
            }
            let ended = groups.iter().filter(|g| g.left == 0).count();
            if done != ended {
                done = ended;
                self.status(id, &format!("{done} of {} goals returned", groups.len()));
            }
        }
        let missing = groups.iter().filter(|g| g.failed).count();
        if missing > 0 {
            return Err(format!(
                "{missing} of {done} goals need attention. Check their results."
            ));
        }
        Ok(format!("{done} goals returned."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_dependency_points_backwards() {
        for n in 1..=10 {
            for i in 0..=11 {
                for j in 0..=11 {
                    assert_eq!(
                        dependencies(n, vec![vec![i, j]]).is_ok(),
                        j > 0 && j < i && i <= n
                    );
                }
            }
        }
        assert!(dependencies(4, vec![vec![3, 1, 1]]).is_err());
        assert!(dependencies(4, vec![vec![3, 1], vec![3, 2]]).is_err());
    }
}
