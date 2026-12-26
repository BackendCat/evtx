use crate::account::Level;

/// What a reason means, for somebody who has never seen this format. The
/// account keeps the short reason. docs/json.md lists both.
pub fn explain(why: &str, level: Level) -> &'static str {
    if level != Level::Info {
        if let Some(text) = value(why) {
            return text;
        }
    }
    match why {
        "dirty file header" | "next record ID is behind the records" => {
            "copied while the log was open, or never closed: its header is older than its events"
        }
        "chunk beyond declared count" => {
            "events in blocks that the header doesn't count yet. They were read, but some programs skip them"
        }
        "oldest chunk follows the newest" => {
            "the log was full and went round: its newest events stand before the oldest"
        }
        "nonzero slack" => "old bytes behind the last event of a block",
        "file declares no CRC" | "chunk declares no CRC" => {
            "no checksums: nobody can tell whether bytes were changed"
        }
        "unknown file flags" | "unknown chunk flags" => "a flag that this program doesn't know",
        "file header padding" => "bytes in a part of the file header that should be empty",
        "framing resumed from live suffix" => "reading went on behind a broken event",
        "table link outside live data"
        | "table cycle or duplicate entry"
        | "invalid name in table"
        | "overlapping name entries"
        | "XML name hash in table"
        | "wrong name bucket"
        | "short template in table"
        | "invalid template in table" => {
            "the lookup table of a block is broken. The events were read without it"
        }
        "illegal XML character"
        | "unpaired surrogate"
        | "illegal ANSI control"
        | "invalid SYSTEMTIME" => {
            "a value that XML can't hold was replaced. The event is marked partial"
        }

        "missing declared chunks" => "the file is shorter than its header says: the end is missing",
        "short chunk" => "the file ends inside a block: the end is missing",
        "short file header" | "missing file header" => "the file is too short to be a log",
        "file signature" => "this is no .evtx file, or its beginning was overwritten",
        "header sizes or version" => "the file header has sizes or a version that no log has",
        "file CRC" => "the checksum of the file header is wrong",
        "inconsistent chunk numbers" => "the header's block numbers contradict each other",
        "declared chunk is empty" => "a block that should hold events is all zeros",
        "chunk signature" => "a block that doesn't begin like one: its events were not read",
        "free space offset" => "a block with an impossible end: its events were not read",
        "chunk header size" => "a block header of the wrong size",
        "chunk header CRC" => "the checksum of a block header is wrong",
        "record data CRC" => {
            "the checksum over the events of a block is wrong. They were read, but can be changed"
        }
        "CRC flags disagree" => "a block has its checksums turned on or off against the file",
        "inconsistent number and ID ranges" => "the first and last event numbers of a block disagree",
        "chunk out of sequence" | "broken circular sequence" => {
            "the event numbers jump between two blocks: events are missing or were moved"
        }
        "record ID out of sequence" => {
            "the event numbers jump inside a block: events are missing or were changed"
        }
        "last record offset" | "last record ID" | "last record in empty chunk" => {
            "a block doesn't end with the event that its header names"
        }
        "records after the last one are gone" => {
            "the header has counted more events than there are: the newest ones are missing"
        }
        "bytes after end token" => {
            "an event is followed by hidden bytes. Tools that delete events leave this"
        }
        "record size" | "record size copy" | "record signature" | "short record" => {
            "a broken event. If some of it could be read, it is marked partial"
        }
        "gap after torn frame" => "bytes behind a broken event that could not be read",
        "output limit" => "an event of more than 8 MiB was left out",
        "expansion budget" | "expansion budget of the chunk" => {
            "events that grow beyond any real one when they are unpacked were left out"
        }
        "duplicate Sigma field"
        | "reserved Sigma field"
        | "Sigma field limit"
        | "Sigma field path limit"
        | "invalid System EventID" => {
            "events that don't fit into flat fields were left out. --flat has them"
        }

        "cannot stat file" | "cannot open file" => "can't be opened",
        "cannot read folder" => "the folder can't be read",
        "expected a regular file" => "neither a file nor a folder",
        "path is not UTF-8" => "a name that isn't UTF-8 was skipped",
        "incomplete read" => "reading broke off",
        "unexpected data or read error after file size" => "the file grew while it was read",
        "event output failure, stream incomplete" => "the events could not be written",
        "no .evtx file in folder" => "no file here ends in .evtx",
        "account does not cover the file" => "a fault of this program: please report it",
        "chunk worker unavailable" | "chunk worker disconnected" => {
            "a fault of this program: please report it"
        }
        _ => "events that can't be unpacked",
    }
}

fn value(why: &str) -> Option<&'static str> {
    match why {
        "illegal XML character"
        | "unpaired surrogate"
        | "illegal ANSI control"
        | "invalid SYSTEMTIME" => Some(
            "events with a value that can't be written exactly were left out. --flat has them",
        ),
        _ => None,
    }
}
