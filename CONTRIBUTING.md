# Contributing

Lookout is unofficial firmware for the Radtel RT-950 Pro, built from Ferrite. Report Lookout bugs and ideas at [github.com/sagejw-svg/lookout/issues](https://github.com/sagejw-svg/lookout/issues). Only a bug that also happens on official Ferrite goes upstream to [Ferrite](https://github.com/FerriteFW/ferrite/issues).

[Discussions](https://github.com/sagejw-svg/lookout/discussions) are for ideas and questions.

Lookout Discord: https://discord.gg/e8VaTC8xrV

## Issues

- **Bugs:** the Lookout version line, the build, the steps, what you expected, and the radio state. Use the bug report form.
- **Ideas:** the problem first, then the idea. Example: GPS satellite sky view. Use the feature idea form, or start a Discussion.
- **Scan lists and label packs:** the area, the frequencies, and the source. The public tree names one local area, Bradley, CA. Public images default to `NOCALL`.

Do not put a personal callsign, a street address, or a private coordinate in an issue.

## Pull requests

Pull requests are welcome under the repo's [PolyForm Noncommercial License 1.0.0](LICENSE.md), with a Developer Certificate of Origin sign-off. Lookout does not use Ferrite's contributor agreement.

- Sign off each commit with `Signed-off-by: Your Name <email>`, and tick the DCO box in the pull request.
- Keep one fix or feature in a pull request, and name the issue it addresses.
- A change to what the radio shows follows [UI-RULES.md](UI-RULES.md).
- Say how you tested it: the tests, the simulator, a browser, or a radio and which build.

## Rules

- SIGINT features stay receive-only. Lookout does not add transmit tricks for scanning, decoding, or unattended watch.
- Do not include stock radio firmware code, flash dumps, recordings of someone else's traffic, the SI4732 SSB patch, or GPL code.
- Do not write the radio's calibration or MCU option bytes.
- Say how the change was tested.
