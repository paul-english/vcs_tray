# VCS Tray

This is a tray icon application that makes it easy to see the status of your git repositories. It will quickly index your home directory for git repos and surface any repos with a dirty stage, unpushed commits, or no remotes.

## Platform Support

- **macOS**: ✅ Native menu bar app
- **Linux**: ✅ System tray

## Installation

### macOS (Using an `.app` bundle)

```bash
# Build and open the app bundle
make open-bundle

# Or build only:
make bundle
open target/release/bundle/osx/VCS\ Tray.app
```

#### TODO
- [ ] setup auto-startable service, e.g. systemd

### Linux

```bash
make install
```

