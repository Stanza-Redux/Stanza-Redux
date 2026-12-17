// SPDX-License-Identifier: GPL-2.0-or-later
//! Speech engines are process-wide. Only the reader which owns the current utterance
//! can stop it or receive its callbacks, including when two desktop windows are open.
use super::{App, Scope};
use day_part_speech::{SpeechEnd, Support};
use std::cell::{Cell, RefCell};

#[derive(Clone, Copy)]
struct Utterance {
    serial: u64,
    request: u64,
    reader: App,
    scope: Scope,
}
thread_local! {
    static CURRENT: RefCell<Option<Utterance>> = const { RefCell::new(None) };
    static SERIAL: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn capability() -> &'static str {
    if day_part_speech::available() == Support::Unsupported
        || cfg!(all(target_os = "linux", not(stanza_speech_boundaries)))
    {
        // The older crates.io Linux backend reports queue acceptance only.
        return "none";
    }
    #[cfg(stanza_speech_boundaries)]
    if day_part_speech::supports_boundaries() {
        return "boundaries";
    }
    "lines"
}

fn report(entry: Utterance, kind: &str, offset: u32) {
    if entry.scope.is_alive() && entry.reader.reader_scope.try_get() == Some(Some(entry.scope)) {
        let command = format!("stanza.speechResult({},'{kind}',{offset})", entry.request);
        day::task(async move {
            if entry.scope.is_alive()
                && entry.reader.reader_scope.try_get() == Some(Some(entry.scope))
            {
                let _ = entry.reader.js.eval(command).await;
            }
        });
    }
}

fn deliver(serial: u64, kind: &'static str, offset: u32) {
    day::reactive::on_main(move || {
        let owner = CURRENT.with_borrow_mut(|slot| {
            let active = (*slot).filter(|entry| entry.serial == serial)?;
            if kind != "boundary" {
                *slot = None;
            }
            Some(active)
        });
        if let Some(owner) = owner {
            report(owner, kind, offset);
        }
    });
}

pub(super) fn stop(scope: Scope, request: Option<u64>) {
    let entry = CURRENT.with_borrow_mut(|slot| {
        if slot.is_some_and(|e| e.scope == scope && request.is_none_or(|id| e.request == id)) {
            slot.take()
        } else {
            None
        }
    });
    if entry.is_some() {
        day_part_speech::stop();
    }
}

pub(super) fn speak(reader: App, data: &serde_json::Value) {
    let (Some(scope), Some(request), Some(text)) = (
        reader.reader_scope.get_untracked(),
        data["id"].as_u64(),
        data["text"].as_str(),
    ) else {
        return;
    };
    if text.is_empty() || text.len() > 16_384 {
        return;
    }
    let serial = SERIAL.with(|next| {
        let n = next.get().wrapping_add(1);
        next.set(n);
        n
    });
    let entry = Utterance {
        serial,
        request,
        reader,
        scope,
    };
    if let Some(previous) = CURRENT.replace(Some(entry)) {
        day_part_speech::stop();
        report(previous, "stopped", 0);
    }
    let ended = move |end| {
        let kind = match end {
            Ok(SpeechEnd::Finished) => "finished",
            Ok(SpeechEnd::Stopped) => "stopped",
            Ok(SpeechEnd::Unobserved) | Err(_) => "failed",
        };
        deliver(serial, kind, 0);
    };
    #[cfg(stanza_speech_boundaries)]
    {
        let language = data["language"]
            .as_str()
            .filter(|s| s.len() < 128)
            .unwrap_or("");
        let notify = move |event| match event {
            day_part_speech::SpeechEvent::Boundary(offset) => deliver(serial, "boundary", offset),
            day_part_speech::SpeechEvent::End(end) => ended(end),
        };
        #[cfg(stanza_speech_rate)]
        let _ = day_part_speech::speak_tracked_at_rate(
            text,
            language,
            super::READ_ALOUD_SPEED.get_untracked() as f32,
            notify,
        );
        #[cfg(not(stanza_speech_rate))]
        let _ = day_part_speech::speak_tracked(text, language, notify);
    }
    #[cfg(not(stanza_speech_boundaries))]
    let _ = day_part_speech::speak_until_done(text, ended);
}
