# Status against the v1 goals

[SPEC.md](../SPEC.md), section 13, lists the v1 acceptance criteria. Status:

- Met: precision of at least 0.95 at Balanced on the calibration pairs (0.958).
- Met: no dataset images are committed to the repository.
- Met: no code path deletes a file permanently. A test guards this.
- Met: every move writes a CSV log, and Undo restores the files.
- Met: it works fully offline.
- Met: it installs from installers built by CI.
- Not met: grouping every synthetic variant with its source (section 9.1). That test is still ignored. Exact copies, JPEG q70 re-saves and brightness changes group with their source. Shifted, rotated and cropped copies often do not: at Loose, 41 of 176 fall out of their source's group, and at Balanced, 57 do. Most of these are 5% shifts.
- Not met: the speed and memory goals for camera photos. Peak memory in Fast mode is 471 to 1,005 MB against a 400 MB goal (Light mode: 208 to 681 MB).
- Not tested: a machine with 4 GB of RAM.
