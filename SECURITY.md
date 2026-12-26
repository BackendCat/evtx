# Security

## Report a problem

Please use **Report a vulnerability** on the repository's Security tab.
If private reporting is unavailable, ask for a private contact in a
public issue without giving details of the fault. Only the latest release
receives fixes.

Include the version, command, exit status and what you expected. Reproduce
the problem with a synthetic file or a [public sample](https://github.com/omerbenamram/evtx/tree/v0.18.0/samples).
Logs and diagnostic output can expose people, paths and commands. Keep
incident data private.

Useful reports include a silent omission, a wrong byte range, unexpected
terminal output, ambiguous JSON keys, excessive resource use, or a build
that skips a proof. A wrong assumption in a specification matters even
when the proof passes.

## Handling an untrusted log

- Keep the original separate. Use a stable copy under an account with
  limited access. A link in the folder can point outside the copy. The
  overview counts links, and doesn't follow those to folders.
- Write into a fresh private directory. The shell opens redirects before
  evtx runs. A link or a reused name could overwrite the input.
- Limit memory, time and disk space. In our tests 1 MiB of a hostile log
  made 1 GB of output in 4 seconds, with under 100 MB of memory.
  Keep stdout, stderr and the status together.
- Treat decoded values as untrusted data. Tools that print raw strings
  can restore control characters escaped in the original JSON.
- Check critical events against another source. Someone able to rewrite
  the file can remove events and repair checksums. See the
  [limits](docs/guarantees.md#what-we-do-not-promise).
