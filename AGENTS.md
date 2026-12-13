# Kuru Browser Workspace Rules
- **Edit-Only Default**: Apply only the exact requested edits, verify by reading the edited files on disk, report the exact file paths and line numbers, and stop immediately. Never run any build, link, preliminary type check, workspace test, linter, dependency check, or smoke run unless the prompt explicitly contains the exact words `BUILD NOW`.
- **BUILD NOW Procedure**: Only when `BUILD NOW` is present, close any running Kuru process and run one single offline build of the Kuru app package using the default debug profile. Never run a preliminary check pass, never set or override Cargo debug environment variables, and never modify the Servo patches folder.
- **Post-Build Report**: After a `BUILD NOW` run, report only whether Servo was skipped, the build result, and the fresh modified timestamp of the debug Kuru executable.
- **Zero Bloat**: Never add unrequested features, external override files, or log and recording files.
