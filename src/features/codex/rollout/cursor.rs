//! Read bounded JSONL slices across partial writes, truncations and seek hints.
use super::{events::Events, Head};
use crate::features::progress::{Ms, Sample};
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

const CHUNK: usize = 64 * 1024;
const CONTROL_LIMIT: usize = 1024 * 1024;
const LOOKBACK: u64 = 8 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Cursor {
    offset: u64,
    pending: Vec<u8>,
    discard: bool,
    events: Events,
    hint: u64,
}

impl Cursor {
    pub(super) fn for_plan(offset: Option<i64>) -> Self {
        Self {
            events: Events::new(true),
            hint: offset.unwrap_or(0).max(0) as u64,
            ..Default::default()
        }
    }

    pub(super) fn changed(&self, path: &Path) -> bool {
        !self.events.reject && path.metadata().is_ok_and(|m| m.len() != self.offset)
    }

    pub(super) fn plan(&self, turn: &str) -> Option<((u32, u32), Ms)> {
        if self.events.reject || self.events.sample.turn != turn {
            return None;
        }
        Some((self.events.sample.plan?, self.events.plan_at))
    }

    pub(super) fn sample(&mut self) -> Option<Sample> {
        self.events.evidence_sample()
    }

    fn consume(&mut self, bytes: &[u8], head: &Head) {
        for block in bytes.split_inclusive(|&b| b == b'\n') {
            let end = block.last() == Some(&b'\n');
            let length = self.pending.len() + block.len();
            if !self.discard && length > CHUNK {
                // Large tool results are skipped. Metadata and terminal events
                // can also be long, so give just those a bounded larger limit.
                // A write boundary may split the event name. Classify against
                // the beginning of the *whole* line without copying its body.
                let mut header = [0; 256];
                let first = self.pending.len().min(header.len());
                let extra = block.len().min(header.len() - first);
                header[..first].copy_from_slice(&self.pending[..first]);
                header[first..first + extra].copy_from_slice(&block[..extra]);
                let prefix = &header[..first + extra];
                let control = !self.events.meta
                    || ["task_complete", "turn_aborted", "task_failed"]
                        .iter()
                        .any(|k| prefix.windows(k.len()).any(|w| w == k.as_bytes()));
                if !control || length > CONTROL_LIMIT {
                    self.discard = true;
                    self.pending.clear()
                }
            }
            if !self.discard {
                if self.pending.is_empty() && end {
                    self.events.line(block, head)
                } else {
                    self.pending.extend_from_slice(block);
                    if end {
                        let tmp = std::mem::take(&mut self.pending);
                        self.events.line(&tmp, head);
                    }
                }
            }
            if end {
                self.discard = false
            }
        }
    }

    fn read_metadata(&mut self, file: &mut File, buf: &mut [u8], head: &Head) -> io::Result<()> {
        // Read at most the metadata record before seeking to the bounded tail.
        while !self.events.meta && self.pending.len() < CONTROL_LIMIT {
            let n = file.read(buf)?;
            if n == 0 {
                break;
            }
            if let Some(end) = buf[..n].iter().position(|b| *b == b'\n') {
                self.consume(&buf[..=end], head);
                break;
            }
            self.consume(&buf[..n], head);
            if self.discard {
                break;
            }
        }
        if !self.events.meta {
            self.events.reject = true;
        }
        Ok(())
    }

    pub(super) fn refresh(&mut self, head: &Head, path: &Path) -> io::Result<()> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        if len < self.offset {
            *self = Self {
                events: Events::new(self.events.plan_only),
                ..Self::default()
            };
        }
        if self.events.reject || len == self.offset {
            return Ok(());
        }
        let mut buf = vec![0; CHUNK];
        let lookback = if self.events.plan_only {
            512 * 1024
        } else {
            LOOKBACK
        };
        if self.offset == 0 && (len > lookback || self.hint > 0) {
            self.read_metadata(&mut file, &mut buf, head)?;
            if !self.events.meta {
                return Ok(());
            }
            if self.hint > 0 && self.hint <= len {
                self.offset = self.hint;
            }
            if !self.events.plan_only && len - self.offset > lookback {
                self.offset = len - lookback;
                self.discard = true;
            }
        }
        if self.events.plan_only && len - self.offset > lookback {
            // A plan frequently precedes a large attachment or tool result.
            // Also scan the first two blocks from the indexed turn (or the
            // current cursor). Still require an actual matching task_started.
            file.seek(SeekFrom::Start(self.offset))?;
            let tail = len - lookback;
            let through = (self.offset + 2 * CHUNK as u64).min(tail);
            while self.offset < through && !self.events.reject {
                let n =
                    file.read(&mut buf[..(through - self.offset).min(CHUNK as u64) as usize])?;
                if n == 0 {
                    return Ok(());
                }
                self.consume(&buf[..n], head);
                self.offset += n as u64;
            }
            if self.offset < tail {
                self.offset = tail;
                self.pending.clear();
                self.discard = true;
            }
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let end = len.min(self.offset + lookback);
        while self.offset < end && !self.events.reject {
            let n = file.read(&mut buf[..(end - self.offset).min(CHUNK as u64) as usize])?;
            if n == 0 {
                break;
            }
            self.consume(&buf[..n], head);
            self.offset += n as u64;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fixture::{thread_id, turn_id};
    use crate::features::progress::Stage;
    #[test]
    fn terminal_event_split_inside_name_with_a_long_final_message() {
        let head = Head {
            id: thread_id(5),
            ..Default::default()
        };
        let mut cur = Cursor::default();
        cur.events.meta = true;
        cur.events.sample.turn = turn_id(5);
        let prefix = br#"{"timestamp":"2026-12-12T00:00:00Z","type":"event_msg","payload":{"type":"task_com"#;
        cur.consume(prefix, &head);
        let remainder = format!(
            "plete\",\"turn_id\":\"{}\",\"last_agent_message\":\"{}\"}}}}\n",
            turn_id(5),
            "X".repeat(125000)
        );
        for chunk in remainder.as_bytes().chunks(CHUNK) {
            cur.consume(chunk, &head);
        }
        assert_eq!(cur.events.sample.stage, Stage::Done);
        assert!(cur.pending.is_empty());
    }
}
