//! Saved meetings: a title, the lines that were said, who said them, and a
//! summary. Rows live in `waveform.db`; the recordings sit beside it under
//! `meetings/<id>/` as one WAV per track.
//!
//! A meeting is not a dictation. It has several speakers, runs for an hour,
//! and what is wanted afterwards is the record rather than the words in a
//! text field -- so it is its own table rather than ten thousand rows in
//! history, and the Transcripts page does not fill with it.

use crate::store::Database;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Where a meeting is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Audio is arriving; lines land as phrases are transcribed.
    Recording,
    /// Stopped; speakers are being tagged and the summary written.
    Processing,
    /// Everything that can be done has been.
    Ready,
    /// Processing stopped early; `stage` says why. The transcript is intact.
    Failed,
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            State::Recording => "recording",
            State::Processing => "processing",
            State::Ready => "ready",
            State::Failed => "failed",
        }
    }

    fn parse(value: &str) -> State {
        match value {
            "recording" => State::Recording,
            "processing" => State::Processing,
            "failed" => State::Failed,
            _ => State::Ready,
        }
    }
}

/// Which side of the call a line came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Track {
    /// The microphone: the person at this Mac.
    Mic,
    /// What the Mac was playing: everyone else.
    System,
}

impl Track {
    pub fn as_str(self) -> &'static str {
        match self {
            Track::Mic => "mic",
            Track::System => "system",
        }
    }

    fn parse(value: &str) -> Track {
        if value == "mic" {
            Track::Mic
        } else {
            Track::System
        }
    }
}

/// The label on a microphone line that is the other side of the call coming
/// back in through the Mac's speakers. Kept, so tagging can change its mind,
/// but never shown or summarised.
pub const ECHO: &str = "echo";

/// The raw speaker label given to every line from the microphone.
pub const LOCAL_SPEAKER: &str = "me";

/// Something processing skipped or could not do, for the window to show as
/// a banner with a button rather than a sentence in a corner.
///
/// `kind` is one of: `interrupted`, `other-side-not-heard`, `no-summary-key`,
/// `speaker-tool-missing`, `summary-failed`, `summary-unparsed`,
/// `nothing-said`. `text` says it in words for anywhere that only has words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub kind: String,
    pub text: String,
}

impl Note {
    pub fn new(kind: &str, text: impl Into<String>) -> Self {
        Self {
            kind: kind.to_string(),
            text: text.into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meeting {
    pub id: String,
    pub title: String,
    /// Milliseconds since the epoch.
    pub created_at: u64,
    pub duration_ms: u64,
    pub state: State,
    /// What processing is doing now, or why it stopped.
    pub stage: Option<String>,
    pub language: String,
    pub speech_model: String,
    /// Raw speaker label to the name the user gave it.
    pub speakers: BTreeMap<String, String>,
    /// The summary in its fixed shape, when one has been written.
    pub summary: Option<String>,
    pub summary_model: Option<String>,
    /// Whether the other side of the call was recorded too.
    pub has_system_audio: bool,
    /// What processing skipped or could not do.
    pub notes: Vec<Note>,
    /// Whether the user chose the title. Until they do, the summary names
    /// the meeting.
    pub user_titled: bool,
    /// Whether a recording exists on disk to play or save. Read from the
    /// folder, not the row, so a file removed by hand is not promised.
    pub has_audio: bool,
    /// What the user wrote about the meeting themselves, as plain text.
    pub memo: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub idx: i64,
    pub start_ms: u64,
    pub end_ms: u64,
    pub track: Track,
    /// Raw label: `me` for the microphone, `speaker_NN` after tagging, none
    /// for a remote line that has not been tagged yet.
    pub speaker: Option<String>,
    pub text: String,
}

pub struct MeetingsStore {
    db: Database,
    next_id: u64,
}

impl MeetingsStore {
    pub fn new(db: Database) -> Self {
        Self { db, next_id: 0 }
    }

    /// Where a meeting's recordings live.
    pub fn dir(&self, id: &str) -> PathBuf {
        self.db.dir().join("meetings").join(id)
    }

    pub fn create(&mut self, title: &str, language: &str, speech_model: &str) -> Result<Meeting, String> {
        let created_at = now_ms();
        let id = self.fresh_id(created_at)?;
        let title = clean_title(title, created_at);
        self.db
            .with(|connection| {
                connection.execute(
                    "INSERT INTO meetings
                        (id, title, created_at, duration_ms, state, stage, language, speech_model,
                         speakers, summary, summary_model, has_system_audio)
                     VALUES (?1, ?2, ?3, 0, 'recording', NULL, ?4, ?5, '{}', NULL, NULL, 0)",
                    params![id, title, created_at as i64, language, speech_model],
                )
            })
            .map_err(describe)?;
        self.get(&id)?.ok_or_else(|| "The meeting was not saved.".to_string())
    }

    /// Every meeting, newest first.
    pub fn list(&self) -> Result<Vec<Meeting>, String> {
        self.db
            .with(|connection| {
                let mut select = connection.prepare_cached(&format!(
                    "{SELECT_MEETING} ORDER BY created_at DESC, rowid DESC"
                ))?;
                let rows = select.query_map([], read_meeting)?;
                rows.collect::<rusqlite::Result<Vec<Meeting>>>()
            })
            .map_err(describe)
            .map(|meetings| meetings.into_iter().map(|meeting| self.with_audio(meeting)).collect())
    }

    pub fn get(&self, id: &str) -> Result<Option<Meeting>, String> {
        self.db
            .with(|connection| {
                connection
                    .query_row(&format!("{SELECT_MEETING} WHERE id = ?1"), [id], read_meeting)
                    .optional()
            })
            .map_err(describe)
            .map(|meeting| meeting.map(|meeting| self.with_audio(meeting)))
    }

    fn with_audio(&self, mut meeting: Meeting) -> Meeting {
        meeting.has_audio = recording_in(&self.dir(&meeting.id)).is_some();
        meeting
    }

    /// The transcript, without the lines speaker tagging found to be echo.
    pub fn lines(&self, id: &str) -> Result<Vec<Line>, String> {
        let mut lines = self.all_lines(id)?;
        lines.retain(|line| line.speaker.as_deref() != Some(ECHO));
        Ok(lines)
    }

    /// Every line, echo included, for speaker tagging to look at again.
    pub fn all_lines(&self, id: &str) -> Result<Vec<Line>, String> {
        self.db
            .with(|connection| {
                let mut select = connection.prepare_cached(
                    "SELECT idx, start_ms, end_ms, track, speaker, text
                       FROM meeting_lines WHERE meeting_id = ?1
                      ORDER BY start_ms, idx",
                )?;
                let rows = select.query_map([id], |row| {
                    let track: String = row.get(3)?;
                    Ok(Line {
                        idx: row.get(0)?,
                        start_ms: row.get::<_, i64>(1)?.max(0) as u64,
                        end_ms: row.get::<_, i64>(2)?.max(0) as u64,
                        track: Track::parse(&track),
                        speaker: row.get(4)?,
                        text: row.get(5)?,
                    })
                })?;
                rows.collect()
            })
            .map_err(describe)
    }

    /// Appends a transcribed phrase. Microphone lines are the local speaker
    /// from the start; remote lines wait for tagging.
    pub fn add_line(
        &mut self,
        id: &str,
        track: Track,
        start_ms: u64,
        end_ms: u64,
        text: &str,
    ) -> Result<Line, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Nothing to add.".into());
        }
        let speaker = match track {
            Track::Mic => Some(LOCAL_SPEAKER.to_string()),
            Track::System => None,
        };
        let idx = self
            .db
            .with(|connection| {
                let transaction = connection.transaction()?;
                let idx: i64 = transaction.query_row(
                    "SELECT COALESCE(MAX(idx), -1) + 1 FROM meeting_lines WHERE meeting_id = ?1",
                    [id],
                    |row| row.get(0),
                )?;
                transaction.execute(
                    "INSERT INTO meeting_lines (meeting_id, idx, start_ms, end_ms, track, speaker, text)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![id, idx, start_ms as i64, end_ms as i64, track.as_str(), speaker, text],
                )?;
                transaction.execute(
                    "UPDATE meetings SET duration_ms = MAX(duration_ms, ?2) WHERE id = ?1",
                    params![id, end_ms as i64],
                )?;
                transaction.commit()?;
                Ok(idx)
            })
            .map_err(describe)?;
        Ok(Line {
            idx,
            start_ms,
            end_ms,
            track,
            speaker,
            text: text.to_string(),
        })
    }

    pub fn set_state(&mut self, id: &str, state: State, stage: Option<&str>) -> Result<(), String> {
        self.db
            .with(|connection| {
                connection.execute(
                    "UPDATE meetings SET state = ?2, stage = ?3 WHERE id = ?1",
                    params![id, state.as_str(), stage],
                )
            })
            .map(|_| ())
            .map_err(describe)
    }

    pub fn set_duration(&mut self, id: &str, duration_ms: u64) -> Result<(), String> {
        self.db
            .with(|connection| {
                connection.execute(
                    "UPDATE meetings SET duration_ms = MAX(duration_ms, ?2) WHERE id = ?1",
                    params![id, duration_ms as i64],
                )
            })
            .map(|_| ())
            .map_err(describe)
    }

    pub fn set_has_system_audio(&mut self, id: &str, has: bool) -> Result<(), String> {
        self.db
            .with(|connection| {
                connection.execute(
                    "UPDATE meetings SET has_system_audio = ?2 WHERE id = ?1",
                    params![id, has],
                )
            })
            .map(|_| ())
            .map_err(describe)
    }

    /// Sets the title. From the user, it is theirs from then on (clearing it
    /// hands the naming back); from the summary, it never claims to be.
    pub fn set_title(&mut self, id: &str, title: &str, by_user: bool) -> Result<Meeting, String> {
        let current = self.get(id)?.ok_or_else(|| "That meeting is gone.".to_string())?;
        let cleaned = clean_title(title, current.created_at);
        let user_titled = if by_user {
            !title.trim().is_empty()
        } else {
            current.user_titled
        };
        self.db
            .with(|connection| {
                connection.execute(
                    "UPDATE meetings SET title = ?2, user_titled = ?3 WHERE id = ?1",
                    params![id, cleaned, user_titled as i64],
                )
            })
            .map_err(describe)?;
        self.get(id)?.ok_or_else(|| "That meeting is gone.".to_string())
    }

    /// Tags lines with the speakers diarization found. `tags` pairs a
    /// line's `idx` with its raw label; lines not named keep what they had.
    pub fn tag_lines(&mut self, id: &str, tags: &[(i64, String)]) -> Result<(), String> {
        self.db
            .with(|connection| {
                let transaction = connection.transaction()?;
                for (idx, speaker) in tags {
                    transaction.execute(
                        "UPDATE meeting_lines SET speaker = ?3 WHERE meeting_id = ?1 AND idx = ?2",
                        params![id, idx, speaker],
                    )?;
                }
                transaction.commit()
            })
            .map_err(describe)
    }

    /// Gives a raw speaker label a name; an empty name removes it.
    pub fn rename_speaker(&mut self, id: &str, label: &str, name: &str) -> Result<Meeting, String> {
        let mut meeting = self.get(id)?.ok_or_else(|| "That meeting is gone.".to_string())?;
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            meeting.speakers.remove(label);
        } else {
            meeting.speakers.insert(label.to_string(), name);
        }
        let speakers = serde_json::to_string(&meeting.speakers).unwrap_or_else(|_| "{}".into());
        self.db
            .with(|connection| {
                connection.execute(
                    "UPDATE meetings SET speakers = ?2 WHERE id = ?1",
                    params![id, speakers],
                )
            })
            .map_err(describe)?;
        Ok(meeting)
    }

    pub fn set_notes(&mut self, id: &str, notes: &[Note]) -> Result<(), String> {
        let json = serde_json::to_string(notes).unwrap_or_else(|_| "[]".into());
        self.db
            .with(|connection| {
                connection.execute(
                    "UPDATE meetings SET notes = ?2 WHERE id = ?1",
                    params![id, json],
                )
            })
            .map(|_| ())
            .map_err(describe)
    }

    /// Keeps the user's own notes. Trailing whitespace is not kept.
    pub fn set_memo(&mut self, id: &str, memo: &str) -> Result<Meeting, String> {
        let memo = memo.trim_end();
        let changed = self
            .db
            .with(|connection| {
                connection.execute("UPDATE meetings SET memo = ?2 WHERE id = ?1", params![id, memo])
            })
            .map_err(describe)?;
        if changed == 0 {
            return Err("That meeting is gone.".into());
        }
        self.get(id)?.ok_or_else(|| "That meeting is gone.".to_string())
    }

    pub fn set_summary(&mut self, id: &str, summary: Option<&str>, model: Option<&str>) -> Result<(), String> {
        self.db
            .with(|connection| {
                connection.execute(
                    "UPDATE meetings SET summary = ?2, summary_model = ?3 WHERE id = ?1",
                    params![id, summary, model],
                )
            })
            .map(|_| ())
            .map_err(describe)
    }

    /// Removes the meeting, its lines, and its recordings.
    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        self.db
            .with(|connection| {
                let transaction = connection.transaction()?;
                transaction.execute("DELETE FROM meeting_lines WHERE meeting_id = ?1", [id])?;
                transaction.execute("DELETE FROM meetings WHERE id = ?1", [id])?;
                transaction.commit()
            })
            .map_err(describe)?;
        let _ = std::fs::remove_dir_all(self.dir(id));
        Ok(())
    }

    /// Deletes a meeting's recordings, keeping its transcript and summary.
    pub fn drop_audio(&self, id: &str) {
        let Ok(files) = std::fs::read_dir(self.dir(id)) else {
            return;
        };
        for file in files.flatten() {
            let path = file.path();
            if path.extension().is_some_and(|ext| ext == "wav") {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    /// Deletes the recordings of finished meetings started before
    /// `cutoff_ms`. One still recording or being processed is left alone.
    /// Returns how many meetings lost their audio.
    pub fn drop_audio_before(&mut self, cutoff_ms: u64) -> Result<usize, String> {
        let ids = self
            .db
            .with(|connection| {
                let mut select = connection.prepare(
                    "SELECT id FROM meetings
                      WHERE created_at < ?1 AND state IN ('ready', 'failed')",
                )?;
                let rows = select.query_map([cutoff_ms as i64], |row| row.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<String>>>()
            })
            .map_err(describe)?;
        let mut dropped = 0;
        for id in ids {
            if recording_in(&self.dir(&id)).is_some() {
                dropped += 1;
            }
            self.drop_audio(&id);
        }
        Ok(dropped)
    }

    /// Meetings left `recording` or `processing` by a crash are closed as they
    /// stand, with a note the window turns into "Finish this meeting".
    pub fn close_abandoned(&mut self) -> Result<usize, String> {
        let note = serde_json::to_string(&[Note::new(
            "interrupted",
            "Waveform closed while this was recording. Everything up to that point was kept.",
        )])
        .unwrap_or_else(|_| "[]".into());
        self.db
            .with(|connection| {
                connection.execute(
                    "UPDATE meetings SET state = 'failed', stage = NULL, notes = ?1
                      WHERE state IN ('recording', 'processing')",
                    [note],
                )
            })
            .map_err(describe)
    }

    fn fresh_id(&mut self, created_at: u64) -> Result<String, String> {
        for _ in 0..1_000 {
            self.next_id += 1;
            let id = format!("m{created_at}-{}", self.next_id);
            let taken: bool = self
                .db
                .with(|connection| {
                    connection.query_row(
                        "SELECT EXISTS(SELECT 1 FROM meetings WHERE id = ?1)",
                        [&id],
                        |row| row.get(0),
                    )
                })
                .map_err(describe)?;
            if !taken {
                return Ok(id);
            }
        }
        Err("Could not find a free id for this meeting.".into())
    }
}

const SELECT_MEETING: &str = "SELECT id, title, created_at, duration_ms, state, stage, language, speech_model,
                                     speakers, summary, summary_model, has_system_audio, notes, user_titled, memo
                                FROM meetings";

/// The recording to play or save: both sides mixed, or whichever exists.
/// A header alone (44 bytes) is a file that was opened and never written.
pub fn recording_in(dir: &std::path::Path) -> Option<PathBuf> {
    ["mixed.wav", "mic.wav", "system.wav"]
        .iter()
        .map(|name| dir.join(name))
        .find(|path| std::fs::metadata(path).is_ok_and(|meta| meta.len() > 44))
}

fn read_meeting(row: &rusqlite::Row<'_>) -> rusqlite::Result<Meeting> {
    let state: String = row.get(4)?;
    let speakers: String = row.get(8)?;
    Ok(Meeting {
        id: row.get(0)?,
        title: row.get(1)?,
        created_at: row.get::<_, i64>(2)?.max(0) as u64,
        duration_ms: row.get::<_, i64>(3)?.max(0) as u64,
        state: State::parse(&state),
        stage: row.get(5)?,
        language: row.get(6)?,
        speech_model: row.get(7)?,
        speakers: serde_json::from_str(&speakers).unwrap_or_default(),
        summary: row.get(9)?,
        summary_model: row.get(10)?,
        has_system_audio: row.get::<_, i64>(11)? != 0,
        notes: row
            .get::<_, String>(12)
            .ok()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default(),
        user_titled: row.get::<_, i64>(13)? != 0,
        has_audio: false,
        memo: row.get::<_, Option<String>>(14)?.unwrap_or_default(),
    })
}

/// A title, or one made from the time when none was given.
fn clean_title(title: &str, created_at: u64) -> String {
    let trimmed = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if trimmed.is_empty() {
        default_title(created_at)
    } else {
        trimmed.chars().take(200).collect()
    }
}

/// "Meeting, 1 Oct 14:30" in local time, so two in one day stay apart.
pub fn default_title(created_at: u64) -> String {
    let tm = local_time(created_at);
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = MONTHS.get(tm.tm_mon as usize).copied().unwrap_or("");
    format!(
        "Meeting, {} {month} {:02}:{:02}",
        tm.tm_mday, tm.tm_hour, tm.tm_min
    )
}

/// "2026-10-02 14.30" in local time: sorts in a folder, and has no colon,
/// which Finder would show as a slash.
pub fn local_stamp(created_at: u64) -> String {
    let tm = local_time(created_at);
    format!(
        "{:04}-{:02}-{:02} {:02}.{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min
    )
}

/// Local time without pulling in a timezone crate: ask the C library.
fn local_time(created_at: u64) -> libc_tm {
    let seconds = (created_at / 1_000) as libc_time_t;
    let mut tm = unsafe { std::mem::zeroed::<libc_tm>() };
    unsafe {
        #[cfg(not(windows))]
        localtime_r(&seconds, &mut tm);
        // The UCRT's own name for it, with the arguments the other way round.
        // Its tm has only the nine ints, which lead this struct too.
        #[cfg(windows)]
        _localtime64_s(&mut tm, &seconds);
    }
    tm
}

#[allow(non_camel_case_types)]
type libc_time_t = i64;

#[allow(non_camel_case_types)]
#[repr(C)]
struct libc_tm {
    tm_sec: i32,
    tm_min: i32,
    tm_hour: i32,
    tm_mday: i32,
    tm_mon: i32,
    tm_year: i32,
    tm_wday: i32,
    tm_yday: i32,
    tm_isdst: i32,
    tm_gmtoff: i64,
    tm_zone: *const u8,
}

extern "C" {
    #[cfg(not(windows))]
    fn localtime_r(time: *const libc_time_t, result: *mut libc_tm) -> *mut libc_tm;
    #[cfg(windows)]
    fn _localtime64_s(result: *mut libc_tm, time: *const libc_time_t) -> i32;
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_millis() as u64)
        .unwrap_or(0)
}

fn describe(error: rusqlite::Error) -> String {
    format!("The meeting could not be saved: {error}")
}

/// How far apart, in ms, a mic line and the call's words may be and still be
/// the same speech: the speaker-to-mic delay plus phrases cut differently.
const ECHO_WINDOW_MS: u64 = 2_500;
/// Share of a mic line's words that must appear, in order, in what the call
/// said around it for the line to be its echo.
const ECHO_MATCH: f64 = 0.6;

/// The microphone lines that only repeat what the other side said: the call
/// playing through the speakers, transcribed a second time. Judged on the
/// words, so it works live and without the speaker tool.
pub fn echo_lines(lines: &[Line]) -> Vec<i64> {
    lines
        .iter()
        .filter(|line| line.track == Track::Mic && is_echo(line, lines))
        .map(|line| line.idx)
        .collect()
}

/// The mic lines `line` makes echo now that it has arrived: itself, when it is
/// a mic line repeating the call, or the mic lines a new call line explains.
pub fn echoes_from(line: &Line, lines: &[Line]) -> Vec<i64> {
    match line.track {
        Track::Mic => is_echo(line, lines).then_some(line.idx).into_iter().collect(),
        Track::System => lines
            .iter()
            .filter(|mic| mic.track == Track::Mic && mic.speaker.as_deref() != Some(ECHO) && near(mic, line))
            .filter(|mic| is_echo(mic, lines))
            .map(|mic| mic.idx)
            .collect(),
    }
}

fn near(a: &Line, b: &Line) -> bool {
    b.start_ms <= a.end_ms + ECHO_WINDOW_MS && a.start_ms <= b.end_ms + ECHO_WINDOW_MS
}

fn is_echo(mic: &Line, lines: &[Line]) -> bool {
    let said = words(&mic.text);
    if said.is_empty() {
        return false;
    }
    let mut heard: Vec<&Line> = lines.iter().filter(|line| line.track == Track::System && near(mic, line)).collect();
    if heard.is_empty() {
        return false;
    }
    heard.sort_by_key(|line| (line.start_ms, line.idx));
    let call: Vec<String> = heard.iter().flat_map(|line| words(&line.text)).collect();
    let shared = common_in_order(&said, &call);
    // A word or two ("yeah", "okay") said back is a reply as often as an
    // echo, so short lines must match in full.
    let needed = if said.len() < 3 { 1.0 } else { ECHO_MATCH };
    shared as f64 / said.len() as f64 >= needed
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|word| !word.is_empty())
        .map(|word| word.to_lowercase())
        .collect()
}

/// Length of the longest common subsequence of two word lists.
fn common_in_order(a: &[String], b: &[String]) -> usize {
    let mut row = vec![0usize; b.len() + 1];
    for word in a {
        let mut diagonal = 0;
        for (j, other) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if word == other { diagonal + 1 } else { above.max(row[j]) };
            diagonal = above;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::temp_dir;

    fn line(idx: i64, track: Track, start_ms: u64, end_ms: u64, text: &str) -> Line {
        Line { idx, start_ms, end_ms, track, speaker: None, text: text.into() }
    }

    #[test]
    fn a_mic_line_repeating_the_call_is_echo() {
        let lines = vec![
            line(0, Track::System, 1_000, 4_000, "So the launch moves to Thursday, right after the review."),
            line(1, Track::Mic, 1_300, 3_000, "so the launch moves to Thursday"),
            line(2, Track::Mic, 3_200, 4_500, "right after the review"),
            line(3, Track::Mic, 5_000, 6_000, "Thursday works for me, thanks."),
        ];
        assert_eq!(echo_lines(&lines), vec![1, 2]);
    }

    #[test]
    fn far_apart_or_short_replies_are_not_echo() {
        let lines = vec![
            line(0, Track::System, 1_000, 2_000, "Okay, sounds good to me."),
            line(1, Track::Mic, 20_000, 21_000, "okay sounds good to me"),
            line(2, Track::Mic, 2_100, 2_500, "Sounds great."),
            line(3, Track::Mic, 2_600, 3_000, "Okay."),
        ];
        // "Okay." is a full match of a short line: echo. The rest is not.
        assert_eq!(echo_lines(&lines), vec![3]);
    }

    #[test]
    fn a_late_call_line_catches_the_mic_line_before_it() {
        let mic = line(0, Track::Mic, 1_200, 3_000, "we should ship the beta next week");
        let system = line(1, Track::System, 1_000, 2_900, "We should ship the beta next week.");
        let lines = vec![mic.clone(), system.clone()];
        assert_eq!(echoes_from(&mic, &lines[..1]), Vec::<i64>::new());
        assert_eq!(echoes_from(&system, &lines), vec![0]);
    }

    fn store() -> MeetingsStore {
        MeetingsStore::new(Database::open(&temp_dir("meetings")).database)
    }

    #[test]
    fn a_meeting_starts_recording_with_a_default_title() {
        let mut meetings = store();
        let meeting = meetings.create("  ", "en", "whisper").unwrap();
        assert!(meeting.title.starts_with("Meeting, "), "{}", meeting.title);
        assert_eq!(meeting.state, State::Recording);
        assert_eq!(meeting.duration_ms, 0);
        assert!(meeting.speakers.is_empty());
        assert!(!meeting.has_system_audio);
        assert_eq!(meetings.list().unwrap().len(), 1);
    }

    #[test]
    fn lines_land_in_time_order_and_stretch_the_duration() {
        let mut meetings = store();
        let id = meetings.create("Standup", "en", "w").unwrap().id;
        meetings.add_line(&id, Track::System, 5_000, 8_000, "second").unwrap();
        let first = meetings.add_line(&id, Track::Mic, 0, 3_000, "first").unwrap();
        assert_eq!(first.speaker.as_deref(), Some(LOCAL_SPEAKER));

        let lines = meetings.lines(&id).unwrap();
        assert_eq!(lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), vec!["first", "second"]);
        assert_eq!(lines[1].speaker, None);
        assert_eq!(meetings.get(&id).unwrap().unwrap().duration_ms, 8_000);
    }

    /// Old finished meetings lose their audio and keep their words; one
    /// still recording, or a newer one, is left alone.
    #[test]
    fn dropping_old_audio_keeps_the_transcript() {
        let mut meetings = store();
        let wav = vec![0u8; 1_000];
        let mut ids = Vec::new();
        for state in [State::Ready, State::Recording, State::Ready] {
            let id = meetings.create("x", "en", "w").unwrap().id;
            meetings.add_line(&id, Track::Mic, 0, 1_000, "words").unwrap();
            meetings.set_state(&id, state, None).unwrap();
            std::fs::create_dir_all(meetings.dir(&id)).unwrap();
            std::fs::write(meetings.dir(&id).join("mic.wav"), &wav).unwrap();
            std::fs::write(meetings.dir(&id).join("mixed.wav"), &wav).unwrap();
            ids.push(id);
        }
        meetings
            .db
            .with(|connection| {
                connection.execute(
                    "UPDATE meetings SET created_at = 1_000 WHERE id IN (?1, ?2)",
                    [&ids[0], &ids[1]],
                )
            })
            .unwrap();

        assert_eq!(meetings.drop_audio_before(2_000).unwrap(), 1);

        let old = meetings.get(&ids[0]).unwrap().unwrap();
        assert!(!old.has_audio);
        assert_eq!(meetings.lines(&ids[0]).unwrap().len(), 1);
        assert!(meetings.get(&ids[1]).unwrap().unwrap().has_audio);
        assert!(meetings.get(&ids[2]).unwrap().unwrap().has_audio);
    }

    #[test]
    fn blank_lines_are_refused() {
        let mut meetings = store();
        let id = meetings.create("x", "en", "w").unwrap().id;
        assert!(meetings.add_line(&id, Track::Mic, 0, 1, "  ").is_err());
    }

    #[test]
    fn tagging_names_remote_lines_and_renaming_maps_labels() {
        let mut meetings = store();
        let id = meetings.create("x", "en", "w").unwrap().id;
        let a = meetings.add_line(&id, Track::System, 0, 1_000, "hello").unwrap();
        let b = meetings.add_line(&id, Track::System, 2_000, 3_000, "hi").unwrap();
        meetings
            .tag_lines(&id, &[(a.idx, "speaker_00".into()), (b.idx, "speaker_01".into())])
            .unwrap();
        let lines = meetings.lines(&id).unwrap();
        assert_eq!(lines[0].speaker.as_deref(), Some("speaker_00"));
        assert_eq!(lines[1].speaker.as_deref(), Some("speaker_01"));

        let meeting = meetings.rename_speaker(&id, "speaker_00", "  Priya  ").unwrap();
        assert_eq!(meeting.speakers.get("speaker_00").map(String::as_str), Some("Priya"));
        let meeting = meetings.rename_speaker(&id, "speaker_00", "").unwrap();
        assert!(meeting.speakers.is_empty());
        // Raw labels on the lines are untouched by a rename.
        assert_eq!(meetings.lines(&id).unwrap()[0].speaker.as_deref(), Some("speaker_00"));
    }

    #[test]
    fn state_summary_and_title_are_kept() {
        let mut meetings = store();
        let id = meetings.create("x", "en", "w").unwrap().id;
        meetings.set_state(&id, State::Processing, Some("Tagging speakers…")).unwrap();
        meetings.set_summary(&id, Some("One line.\n\nNext Steps\n- none"), Some("gpt")).unwrap();
        meetings.set_has_system_audio(&id, true).unwrap();
        meetings.set_state(&id, State::Ready, None).unwrap();
        let meeting = meetings.set_title(&id, " Weekly  sync ", true).unwrap();
        assert_eq!(meeting.title, "Weekly sync");
        assert_eq!(meeting.state, State::Ready);
        assert_eq!(meeting.stage, None);
        assert!(meeting.summary.unwrap().starts_with("One line."));
        assert_eq!(meeting.summary_model.as_deref(), Some("gpt"));
        assert!(meeting.has_system_audio);
    }

    #[test]
    fn deleting_removes_lines_and_the_folder() {
        let mut meetings = store();
        let id = meetings.create("x", "en", "w").unwrap().id;
        meetings.add_line(&id, Track::Mic, 0, 1_000, "a").unwrap();
        let dir = meetings.dir(&id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("mic.wav"), b"RIFF").unwrap();

        meetings.delete(&id).unwrap();

        assert!(meetings.get(&id).unwrap().is_none());
        assert!(meetings.lines(&id).unwrap().is_empty());
        assert!(!dir.exists());
    }

    #[test]
    fn a_meeting_left_recording_is_closed_on_the_next_launch() {
        let mut meetings = store();
        let id = meetings.create("x", "en", "w").unwrap().id;
        let done = meetings.create("y", "en", "w").unwrap().id;
        meetings.set_state(&done, State::Ready, None).unwrap();

        assert_eq!(meetings.close_abandoned().unwrap(), 1);
        let meeting = meetings.get(&id).unwrap().unwrap();
        assert_eq!(meeting.state, State::Failed);
        assert_eq!(meeting.stage, None);
        assert_eq!(meeting.notes[0].kind, "interrupted");
        assert_eq!(meetings.get(&done).unwrap().unwrap().state, State::Ready);
    }

    #[test]
    fn notes_round_trip() {
        let mut meetings = store();
        let id = meetings.create("x", "en", "w").unwrap().id;
        meetings
            .set_notes(&id, &[Note::new("no-summary-key", "Summaries need a key.")])
            .unwrap();
        let meeting = meetings.get(&id).unwrap().unwrap();
        assert_eq!(meeting.notes.len(), 1);
        assert_eq!(meeting.notes[0].kind, "no-summary-key");
        meetings.set_notes(&id, &[]).unwrap();
        assert!(meetings.get(&id).unwrap().unwrap().notes.is_empty());
    }

    #[test]
    fn the_memo_round_trips_and_starts_empty() {
        let mut meetings = store();
        let id = meetings.create("x", "en", "w").unwrap().id;
        assert_eq!(meetings.get(&id).unwrap().unwrap().memo, "");
        let meeting = meetings.set_memo(&id, "Ask Sam about the budget\n\n").unwrap();
        assert_eq!(meeting.memo, "Ask Sam about the budget");
        assert!(meetings.set_memo("missing", "x").is_err());
    }

    #[test]
    fn ids_are_distinct_and_newest_lists_first() {
        let mut meetings = store();
        let a = meetings.create("a", "en", "w").unwrap();
        let b = meetings.create("b", "en", "w").unwrap();
        assert_ne!(a.id, b.id);
        assert_eq!(meetings.list().unwrap()[0].id, b.id);
    }

    #[test]
    fn the_default_title_names_the_day_and_time() {
        let title = default_title(1_790_000_000_000);
        assert!(title.starts_with("Meeting, "));
        assert!(title.contains(':'));
    }

    #[test]
    fn the_file_stamp_sorts_and_has_no_colon() {
        let stamp = local_stamp(1_790_000_000_000);
        assert_eq!(stamp.len(), "2026-10-02 14.30".len(), "{stamp}");
        assert!(stamp.starts_with("20"));
        assert!(!stamp.contains(':'));
    }

    /// The summary names a meeting only until the user does; clearing the
    /// title hands the naming back.
    #[test]
    fn the_users_title_is_kept_over_the_summarys() {
        let mut meetings = store();
        let id = meetings.create("", "en", "w").unwrap().id;
        assert!(!meetings.get(&id).unwrap().unwrap().user_titled);

        let named = meetings.set_title(&id, "Launch Timing", false).unwrap();
        assert_eq!(named.title, "Launch Timing");
        assert!(!named.user_titled, "a title from the summary is not the user's");

        let chosen = meetings.set_title(&id, "Friday sync", true).unwrap();
        assert!(chosen.user_titled);
        // The summary's later attempt would be refused by the caller; the
        // store itself keeps the flag for the auto path.
        let again = meetings.set_title(&id, "Other Name", false).unwrap();
        assert!(again.user_titled);

        let cleared = meetings.set_title(&id, "   ", true).unwrap();
        assert!(cleared.title.starts_with("Meeting, "));
        assert!(!cleared.user_titled);
    }

    #[test]
    fn has_audio_reads_the_folder_not_the_row() {
        let mut meetings = store();
        let id = meetings.create("x", "en", "w").unwrap().id;
        assert!(!meetings.get(&id).unwrap().unwrap().has_audio);
        let dir = meetings.dir(&id);
        std::fs::create_dir_all(&dir).unwrap();
        // A header alone is a file that was never written to.
        std::fs::write(dir.join("mic.wav"), vec![0u8; 44]).unwrap();
        assert!(!meetings.get(&id).unwrap().unwrap().has_audio);
        std::fs::write(dir.join("mic.wav"), vec![0u8; 1_000]).unwrap();
        assert!(meetings.get(&id).unwrap().unwrap().has_audio);
        assert!(meetings.list().unwrap()[0].has_audio);
        assert_eq!(recording_in(&dir), Some(dir.join("mic.wav")));
    }
}
