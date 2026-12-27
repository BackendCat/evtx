"""Exercise the XML comparison on synthetic files without external readers."""

from pathlib import Path
import sys

from compare import cache_file, local
import fixture as fx


binary = Path(sys.argv[1]).resolve()
root = Path('comparison')
cache = Path('reference')
assert cache_file(cache, root, root / 'same.evtx') != cache / 'same.evtx.json'
paths = [root / part / 'same.evtx' for part in ('first', 'second')]
for path in paths:
    path.parent.mkdir(parents=True)
assert cache_file(cache, root, paths[0]) != cache_file(cache, root, paths[1])
paths[0].write_bytes(fx.header() + fx.chunk())
# Source precedes the partial marker on the last event of the extra chunk.
paths[1].write_bytes(paths[0].read_bytes() + fx.chunk(3, value=b'a\0\0\xd8b\0'))
assert [key for key, _ in local(binary, paths[0])] == [1, 2]
assert [key for key, _ in local(binary, paths[1])] == [1, 2, 3, 4]
print('comparison keys and partial XML with a source passed')
