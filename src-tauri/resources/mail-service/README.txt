The Windows mail sidecar is published into this directory by:

  pwsh -File scripts/publish-mail-sidecar.ps1

It produces a self-contained single-file CoursePlanner.MailService.exe. The executable is a generated
build artifact and is intentionally not committed. The Tauri bundle includes this directory as a
resource; the Rust bridge resolves resources/mail-service first, then a development build path.
