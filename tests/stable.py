"""Check saved exports and run the installed writer. Usage: stable.py EVTX"""
import json
import re
from pathlib import Path
import subprocess
import sys

from contextlib import chdir
from tempfile import TemporaryDirectory
import fixture
import removed


def capture(program, mode="--flat", summary=True):
    Path("clean.evtx").write_bytes(fixture.header() + fixture.chunk())
    Path("loss.evtx").write_bytes(fixture.header() + fixture.chunk(kind=2, value=b"\xff"))
    hidden = fixture.header() + fixture.chunk()
    removed.hide(hidden, 2)
    Path("covered.evtx").write_bytes(hidden)
    def run(*args):
        p = subprocess.run([program, *args], capture_output=True, timeout=5)
        return [p.returncode, p.stdout.decode(), p.stderr.decode()]
    out = {name: run(mode, "--account-json", name + ".evtx")
           for name in ["clean", "loss", "covered", "absent"]}
    for flag in ["--xml", "--jsonl"] + (["--summary"] if summary else []):
        out[flag] = run(flag, "--account-json", "clean.evtx")
    return out


def unique(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError("duplicate field")
    return result


def read_flat(text, status):
    """Read a completed capture. Keep marks even when status is zero."""
    if not text.endswith("\n") or type(status) is not int or status not in (0, 1, 2):
        raise ValueError("unfinished")
    *lines, last = text[:-1].split("\n")
    if last != '{"__end":"evtx","records":%d,"status":%d}' % (len(lines), status):
        raise ValueError("trailer")
    events = []
    for line in lines:
        row = json.loads(line, object_pairs_hook=unique)
        if not isinstance(row, dict) or "__end" in row:
            raise ValueError("event")
        if list(row)[:4] != ["__file", "__offset", "__id", "__written"]:
            raise ValueError("metadata order")
        for key, value in row.items():
            if isinstance(value, str):
                continue
            if not (re.fullmatch(r"EventID(?:#(?:[2-9]|[1-9][0-9]+))?", key)
                    and type(value) is int and 0 <= value <= 65535):
                raise ValueError(key)
        for key in ("__partial", "__hidden"):
            if key in row and row[key] != "true":
                raise ValueError(key)
        if "__source" in row and row["__source"] not in ("covered", "slack", "extra", "carved"):
            raise ValueError("source")
        if ("__hidden" in row) != (row.get("__source") == "covered"):
            raise ValueError("hidden")
        events.append(row)
    return events


def check(out, legacy=False):
    from xml.etree import ElementTree
    for status, text, account in out.values():
        assert all("kind" in json.loads(s) for s in account.rstrip("\n").split("\n"))
    for name, code in [("clean", 0), ("loss", 0), ("covered", 1), ("absent", 2)]:
        status, text, _ = out[name]
        assert status == code
        rows = read_flat(text, status)
        assert len(rows) == (0 if code == 2 else 2)
        if name == "clean":
            assert [r["Event"] for r in rows] == [fixture.TEXT, "ok"]
            assert not any("__partial" in r or "__hidden" in r for r in rows)
        if name == "loss":
            assert rows[1]["__partial"] == "true"
        if name == "covered":
            if legacy:
                assert "event hidden behind another" in out[name][2]
                assert rows[1]["__partial"] == "true" and "__hidden" not in rows[1]
            else:
                assert rows[1]["__hidden"] == "true" and rows[1]["__source"] == "covered"
                assert "__partial" not in rows[1]
    xml = out["--xml"][1]
    assert [e.text for e in ElementTree.fromstring("<log>" + xml + "</log>")] == [fixture.TEXT, "ok"]
    assert [json.loads(s)["id"] for s in out["--jsonl"][1].strip().split("\n")] == ["1", "2"]
    if "--summary" in out:
        assert "clean.evtx" in out["--summary"][1]


if __name__ == "__main__" and len(sys.argv) > 1:
    program = Path(sys.argv[1]).resolve(strict=True)
    for tag in ["v0.1.0", "v0.2.0", "v0.2.1"]:
        old = json.loads((Path(__file__).parent / "exports" / (tag + ".json")).read_text())
        check(old, tag == "v0.1.0")
    with TemporaryDirectory() as work, chdir(work):
        current = capture(program)
        check(current)
        assert current == capture(program, "--flat-v1")
    for name in ["clean", "loss", "covered", "absent"]:
        assert old[name][:2] == current[name][:2]
    good = current["loss"][1]
    line = good.splitlines()[0]
    swapped = list(json.loads(line).items())
    swapped[0], swapped[1] = swapped[1], swapped[0]
    for damaged in [json.dumps(dict(swapped)),
                    line[:-1] + ',"EventID":NaN}',
                    line[:-1] + ',"Other":7}',
                    line[:-1] + ',"EventID":65536}',
                    line.replace('{"__file"', '{"__end":"evtx","__file"'),
                    line.replace('{"__file"', '{"__file":"duplicate","__file"'),
                    line.replace('{"__file"', '{"__source":"covered","__file"'),
                    line.replace('{"__file"', '{"__hidden":"true","__file"')]:
        try:
            read_flat(good.replace(line, damaged), 0)
        except ValueError:
            continue
        raise AssertionError("accepted bad metadata")
    for bad in [good[:-1], good + "\n", good.replace('"true"', 'true'),
                good.replace('"records":2', '"records":true'),
                good.replace('"status":0', '"status":1'),
                good.replace('"status":0', '"status":0,"v":1')]:
        try:
            read_flat(bad, 0)
        except ValueError:
            continue
        raise AssertionError("accepted bad capture")
    print("three published exports, both selectors and fourteen refusals passed")
