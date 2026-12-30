# Contributing

Issues and pull requests are welcome. `./ci.sh` is every check there is, and
GitHub Actions runs the same file. It needs
[rustup](https://rustup.rs) (the version and the WebAssembly target come from
`rust-toolchain.toml`), Python 3, Node 22.18 or newer and Chromium or Google
Chrome (`CHROME=/path` if it is not found). See the [README](README.md) for
running the page.

## How-tos

Short guides, for people and for coding assistants:

- [A linear branch](.agents/skills/linear-branch/SKILL.md)
- [Test on GitHub](.agents/skills/test-on-github/SKILL.md)
- [Add a test without leaving a hole](.agents/skills/add-a-test/SKILL.md)
- [A wait that runs out is a failure](.agents/skills/timeouts-fail/SKILL.md)
- [What protects people](.agents/skills/protective-warning/SKILL.md)
- [Seeing no movement is not "safe"](.agents/skills/not-found-is-a-claim/SKILL.md)
- [Blind review](.agents/skills/blind-review/SKILL.md)
