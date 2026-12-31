use super::agent::{self, Moment};
use super::desk::{now, Desk};
use super::hook;
use super::journal::{Line, What};
use super::ledger::Ledger;
use super::say::{self, Word};
use super::team::Others;
use super::work::{State, Work};
use super::{share, tend};
use std::time::{Duration, Instant};

const LOOK: Duration = Duration::from_secs(if cfg!(feature = "test-clock") { 0 } else { 10 });
const SETTLED: Duration = Duration::from_millis(if cfg!(feature = "test-clock") {
    200
} else {
    5_000
});
/// Asking git, or another computer, is done less often, and still less the longer it takes.
const ASK: Duration = Duration::from_secs(60);
const ASK_AT_MOST: Duration = Duration::from_secs(10 * 60);
/// The hook is started with a little more than this.
const PATIENCE: Duration = Duration::from_secs(8 * 60 * 60 - 60);

pub fn wait(id: &str, event: &str) -> Option<String> {
    // Read even where it is not needed: an agent may take a hook that does not listen for a broken one.
    let input = hook::input()?;
    let agent = agent::hooked(id).filter(|agent| agent.can_be_woken())?;
    let at = agent.read(event, &input)?;
    if !matches!(at.moment, Moment::Ended(_)) {
        return None;
    }
    let (start, agents_process) = (Instant::now(), parent());
    std::thread::sleep(SETTLED);
    let awaited = |desk: &Desk| {
        let ledger = desk.ledger();
        waits_for_something(&ledger, at.session) || came(desk, &ledger, at.session).is_some()
    };
    let desks: Vec<Desk> = Desk::of_session(at.session)
        .into_iter()
        .filter(awaited)
        .collect();
    // Its person can be quicker with the next words than this is with its first look.
    let ended = || -> Option<i64> {
        let seen = desks.iter().filter_map(|desk| {
            let session = desk.ledger().sessions.remove(at.session)?;
            Some(session.is_at_rest.then_some(session.at))
        });
        seen.collect::<Option<Vec<i64>>>()?.into_iter().max()
    };
    let has_ended = ended()?;
    let mut asked = Instant::now();
    // An agent that was killed takes nothing down with itself.
    while start.elapsed() < PATIENCE && parent() == agents_process {
        // Its person went on with it. The end of that turn starts another of these.
        if ended()? != has_ended {
            return None;
        }
        for desk in &desks {
            let ledger = desk.ledger();
            if let Some(word) = came(desk, &ledger, at.session) {
                let line = Line {
                    at: now(),
                    agent: agent.name().to_string(),
                    session: at.session.to_string(),
                    told: vec![word.key],
                    what: What::Told,
                    ..Line::default()
                };
                desk.add(&line).ok()?;
                return Some(word.agent);
            }
        }
        if !desks.iter().any(awaited) {
            return None;
        }
        std::thread::sleep(LOOK);
        let pause = (start.elapsed() / 10).clamp(ASK, ASK_AT_MOST);
        if asked.elapsed() >= pause || cfg!(feature = "test-clock") {
            for desk in &desks {
                tend::look(desk);
                let _ = share::exchange(desk, Duration::ZERO);
            }
            asked = Instant::now();
        }
    }
    None
}

#[cfg(unix)]
fn parent() -> u32 {
    std::os::unix::process::parent_id()
}

#[cfg(not(unix))]
fn parent() -> u32 {
    0
}

fn of_session<'a>(ledger: &'a Ledger, session: &'a str) -> impl Iterator<Item = &'a Work> {
    ledger
        .work
        .iter()
        .filter(move |work| work.session == session)
}

fn waits_for_something(ledger: &Ledger, session: &str) -> bool {
    of_session(ledger, session).any(|work| match work.state {
        State::Waiting => true,
        // Whoever takes on what is for anyone may do so next week.
        State::Later => !work.to.is_empty() && !work.is_for_anyone(),
        _ => false,
    })
}

fn came(desk: &Desk, ledger: &Ledger, session: &str) -> Option<Word> {
    let told = &ledger.sessions.get(session)?.told;
    let of_its_own = of_session(ledger, session)
        .filter_map(|work| match work.state {
            State::Later if !work.after.is_empty() => {
                Some(say::can_begin(work, ledger.is_done_before(work)))
            }
            State::Done if !work.answer.is_empty() && !work.is_put_to_a_person() => {
                Some(say::answered(work))
            }
            _ => None,
        })
        .find(|word| !told.contains(&word.key));
    // What teammates ask starts nothing. Only an answer to what this session asked does, once.
    of_its_own.or_else(|| {
        let others = Others::of(desk).filter(|others| others.is_answer_new(ledger, session));
        others?.news(ledger)
    })
}
