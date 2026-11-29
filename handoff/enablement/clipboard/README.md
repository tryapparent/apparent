# Traced AppImage clipboard verification

Use a private Xvfb display, a fresh application profile and a synthetic
`.apparent` bundle. Clear inherited Wayland and desktop bus variables so the
command and reader use the same isolated X11 selection. If `strace -f` reports
`fusermount3: mount failed: Operation not permitted`, run the same AppImage with
`APPIMAGE_EXTRACT_AND_RUN=1` on that invocation. The tracer follows the FUSE
helper, which can lose the privileges needed to mount. Keep this setting local
to the test and preserve the failed FUSE trace.

Run a separate clipboard reader on the same display and check that its text
names the exact synthetic bundle. Read while the CLI still owns the selection
if the fixture has no clipboard manager. For example, a traced test can hold
process exit with `-e inject=exit_group:delay_enter=1000ms` while the reader
waits for the selection. This measures the offered text during the command's
lifetime. Check post-exit persistence separately with a clipboard manager.

For an extract-and-run test in a guest, check
[temporary storage for AppImage verification](../../../capture/desktop/docs/native-testing.md#appimage-extract-and-run-temporary-storage).
