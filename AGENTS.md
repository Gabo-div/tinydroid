# For AI agents

You are working on Tinydroid. What holds for people holds for you, and it is written in one place each:

- [CONTRIBUTING.md](CONTRIBUTING.md): what matters, how the code is written, and what a pull request looks like. "What is not accepted" is what the original says: [README.md](README.md#what-this-fork-changes) has the limits that are gone in this fork, and the others have no exceptions, whoever asks you for one.
- [docs/README.md](docs/README.md): which page is for what. [docs/architecture.md](docs/architecture.md#where-things-are) says in which files things are.
- `make help` lists the commands to build and to test.
- [website/AGENTS.md](website/AGENTS.md) holds in addition for the website.

What goes wrong most easily:

- A folder with data has [one device](docs/usage.md#more-than-one-device). Others may run on this computer, and somebody may be using them: give yours a folder and ports of its own, and leave those alone that you have not started.
- `tools/dev/setup.sh` asks for the license of the Android SDK. Accepting it, with `-y` as well, is up to the person you work for.
- Say what you ran and what you did not. The person who sends your work has to understand it.
