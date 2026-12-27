/// What a reason means, for somebody who has never seen this format. The
/// account keeps the short reason. docs/json.md lists both.
pub fn explain(why: &str) -> &'static str {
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
        "raw chunk scan" => "raw scan without a file header. Chunks may belong to different logs",
        "outside chunk" => "bytes outside recognized chunks",
        "event in slack" => "old records in unused space. This is usual. They can be copies, or of another log",
        "nonzero slack" => "old bytes behind the last event of a block",
        "file declares no CRC" | "chunk declares no CRC" => {
            "no checksums: nobody can tell whether bytes were changed"
        }
        "unknown file flags" | "unknown chunk flags" => "the header has a flag that this program doesn't know",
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
        "illegal XML character" => {
            "a character that XML can't hold: its name stands there, as in [U+0001]. JSON has it as it is"
        }
        "unpaired surrogate" => "unpaired UTF-16 surrogate. U+FFFD stands for it",
        "unknown ANSI code page" => {
            "text in an old code page. It is read as Windows-1252: Russian or Chinese letters come out wrong"
        }
        "invalid SYSTEMTIME" => "invalid date or time. The event shows all eight numbers",

        "missing declared chunks" => "the file is shorter than its header says: the end is missing",
        "short chunk" => "the file ends inside a block: the end is missing",
        "short file header" | "missing file header" => "the file is too short to be a log",
        "file signature" => "this is no .evtx file, or its beginning was overwritten. Try --carve for raw chunks",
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
        "records after a closed header" => {
            "there are events after the last one that the header counts, though it says that the log was closed"
        }
        "bytes after end token" => {
            "an event is followed by hidden bytes. Tools that delete events leave this"
        }
        "event hidden behind another" => {
            "a record covers another event. Look for __hidden in --flat"
        }
        "record size" | "record size copy" | "record signature" | "short record" => {
            "a broken event. If some of it could be read, it is marked partial"
        }
        "gap after torn frame" => "bytes behind a broken event that could not be read",
        "name not printable as XML" => "XML cannot preserve a name or namespace here. Try --jsonl",
        "output limit" => "an event of more than 8 MiB was left out",
        "expansion budget" | "expansion budget of the chunk" => {
            "events that grow beyond any real one when they are unpacked were left out"
        }
        "flat field limit" | "flat field path limit" => {
            "an event exceeds the flat field limits. Try --jsonl"
        }
        crate::flat::KEY_LIMIT => {
            "flat field names exceeded the record limit. Event omitted. Try --jsonl"
        }

        "cannot stat file" | "cannot open file" => "can't be opened",
        "cannot read folder" => "the folder can't be read",
        "expected a regular file" => "neither a file nor a folder",
        "path is not UTF-8" => "a name that isn't UTF-8 was skipped",
        "incomplete read" => "reading broke off",
        "unexpected data or read error after file size" => "the file grew or the final read failed",
        "event output failure, stream incomplete" => "the events could not be written",
        "no .evtx file in folder" => "no file here ends in .evtx",
        "account does not cover the file" => "a fault of this program: please report it",
        "chunk worker unavailable" | "chunk worker disconnected" => {
            "a fault of this program: please report it"
        }
        _ => "events that can't be unpacked",
    }
}
