//! Shows the live picture to other apps as a camera. It decodes only while one of them is looking.

use crate::{engine::Output, Engine};
use look::{glide, Grade, Look, WHOLE};
use std::{sync::{atomic::{AtomicUsize, Ordering::SeqCst}, mpsc, Arc}, thread, time::Duration};
use tokio::{runtime::Handle, sync::broadcast::error::RecvError};
use vcam::{decode::{Decoder, Media}, share::Writer, VirtualCamera};

pub fn start(e: Arc<Engine>) -> thread::JoinHandle<()> {
    let rt = Handle::current();
    thread::spawn(move || {
        let say = |now: &str, error: Option<String>| e.edit(|s| { s.output = now.into(); s.output_error = error; });
        let Ok(_media) = Media::start() else { return say("missing", Some("Windows' video parts are missing.".into())) };
        let (name, _camera) = match &e.config.output {
            Output::Off => return,
            Output::Share(n) => (n.clone(), None),
            Output::System => {
                if !vcam::installed() { return say("missing", None); }
                match VirtualCamera::start() { Ok(c) => (vcam::SHARE.to_string(), Some(c)), Err(x) => return say("missing", Some(x)) }
            }
        };
        say("ready", None);
        let mut gpu = true;
        while !e.stopping.load(SeqCst) {
            match Writer::open(&name).filter(Writer::in_use) {
                None => thread::sleep(Duration::from_millis(200)),
                Some(w) => { say("used", None); feed(&e, &rt, &w, &mut gpu); say("ready", None); }
            }
        }
    })
}

#[derive(PartialEq, Debug)]
enum Pace { Show, Skip, Jump }
/// What to do with the next picture on a busy computer: `behind` more are waiting, `skipped` were not shown just now.
/// Old pictures are skipped so the delay cannot grow, but never all of them: choppy is better than frozen.
fn pace(behind: usize, skipped: usize) -> Pace {
    if behind > 25 { Pace::Jump } else if behind > 2 && skipped < 4 { Pace::Skip } else { Pace::Show }
}

/// Runs until the last app lets go of the camera. Listening to the pictures also keeps the camera sending them.
fn feed(e: &Engine, rt: &Handle, to: &Writer, gpu: &mut bool) {
    // Passed on through a plain channel, so this thread never depends on the async part being alive.
    let (mut from, (tx, frames)) = (e.frames.subscribe(), mpsc::channel());
    let waiting = Arc::new(AtomicUsize::new(0));
    let count = waiting.clone();
    let pass = rt.spawn(async move {
        loop {
            let f = match from.recv().await { Ok(f) => Some(f), Err(RecvError::Lagged(_)) => None, Err(RecvError::Closed) => return };
            count.fetch_add(1, SeqCst);
            if tx.send(f).is_err() { return; }
        }
    });
    let (mut decoder, mut failed, mut wanted) = (None, 0, e.gpu());
    let (mut skipped, mut shown, mut at) = (0, false, e.place());
    // Moving the picture is part of the color step, so without colors it needs a table that changes nothing.
    let same = Arc::new(Grade::new(Look::default().table(2, None), 0.));
    while to.in_use() && !e.stopping.load(SeqCst) {
        let next = frames.recv_timeout(Duration::from_millis(500));
        // Decoding goes on, so the picture continues at once later.
        let still = shown && e.frozen();
        if still { to.keep(); }
        let behind = if next.is_ok() { waiting.fetch_sub(1, SeqCst) - 1 } else { 0 };
        let f = match next {
            Ok(Some(f)) => f,
            Ok(None) => { decoder = None; continue } // some were missed: start again at a key picture
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let pace = pace(behind, skipped);
        // A second late: leave out everything up to a newer key picture.
        if pace == Pace::Jump { decoder = None; continue; }
        // Changed in the settings: switch at the next key picture. Turning it on also tries a failed card again.
        if e.gpu() != wanted { wanted = e.gpu(); *gpu = true; decoder = None; }
        if decoder.is_none() {
            if !f.key { continue; }
            decoder = if *gpu && wanted { Decoder::new(true).ok() } else { None }.or_else(|| Decoder::new(false).ok());
        }
        let Some(d) = &mut decoder else { thread::sleep(Duration::from_secs(1)); continue };
        at = glide(at, e.place());
        d.set_grade(e.grade().or_else(|| (at != WHOLE).then(|| same.clone())));
        d.set_place(at);
        skipped = if pace == Pace::Skip { skipped + 1 } else { 0 };
        d.skip(still || pace == Pace::Skip);
        match d.push(&f.data, f.micros, |p| shown |= to.put(p)) {
            Ok(()) => failed = 0,
            Err(_) => {
                failed += 1;
                // A graphics card that keeps failing, or was just reset: use the processor instead.
                if failed >= 3 && d.uses_gpu() { *gpu = false; }
                decoder = None;
            }
        }
    }
    pass.abort(); // stop listening, so the camera can rest
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Plays 20 seconds. Gives the pictures shown and the longest queue.
    fn play(decode: f64, show: f64) -> (usize, usize) {
        let (mut now, mut next, mut skipped, mut shown, mut worst, mut open) = (0., 0, 0, 0, 0, true);
        while now < 20_000. {
            let arrived = (now / 40.) as usize + 1;
            if next >= arrived { now = arrived as f64 * 40.; continue; }
            let behind = arrived - next - 1;
            let key = next % 13 == 0;
            next += 1;
            worst = worst.max(behind);
            let p = pace(behind, skipped);
            if p == Pace::Jump { open = false; continue; }
            open |= key;
            if !open { continue; }
            now += decode;
            skipped = if p == Pace::Skip { skipped + 1 } else { now += show; shown += 1; 0 };
        }
        (shown, worst)
    }
    #[test]
    fn shows_everything_on_a_normal_computer() { let (shown, worst) = play(5., 5.); assert!(shown >= 499 && worst == 0, "{shown} {worst}"); }
    #[test]
    fn gets_choppy_but_never_freezes_or_falls_far_behind() {
        for (decode, show) in [(20., 40.), (35., 60.), (60., 80.), (120., 60.)] {
            let (shown, worst) = play(decode, show);
            assert!(shown > 25 && worst < 45, "decode {decode}, show {show}: {shown} shown, {worst} waiting");
        }
    }
}
