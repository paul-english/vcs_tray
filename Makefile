PREFIX ?= $(HOME)/.local
BINDIR = $(PREFIX)/bin
SYSTEMD_USER_DIR = $(HOME)/.config/systemd/user

all:
	cargo build --release

install: all
	install -Dm755 target/release/vcs_tray $(DESTDIR)$(BINDIR)/vcs_tray
	sed 's|%h/.local/bin/vcs_tray|$(BINDIR)/vcs_tray|' vcs_tray.service > $(SYSTEMD_USER_DIR)/vcs_tray.service
	chmod 644 $(SYSTEMD_USER_DIR)/vcs_tray.service
	systemctl --user daemon-reload
	systemctl --user enable --now vcs_tray.service

uninstall:
	systemctl --user disable --now vcs_tray.service || true
	rm -f $(DESTDIR)$(BINDIR)/vcs_tray
	rm -f $(SYSTEMD_USER_DIR)/vcs_tray.service
	systemctl --user daemon-reload

clean:
	cargo clean

.PHONY: all install uninstall clean
