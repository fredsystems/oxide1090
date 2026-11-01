# Builds the C oracle harness programs against the pinned readsb sources.
#
# Invoked by the `readsb-harness` flake package with READSB_SRC=<readsb-src>
# and `out` set by the Nix build. See README.md for what each program does.
#
# 1. Copy READSB_SRC to a writable build directory and build readsb's own
#    objects there with readsb's own Makefile, using the same overrides as the
#    `readsb-reference` package, so the objects carry the reference's flags on
#    every architecture.
# 2. Read readsb's final CFLAGS back out of its Makefile.
# 3. Archive every object except the three the harnesses absorb into their own
#    translation unit (readsb.o, sdr_ifile.o, sdr_beast.o) into libreadsb.a.
# 4. Compile every harness/*.c against that archive. Adding a program is
#    adding a .c file; this Makefile does not change.

BUILD := build
BINDIR := harness-bin

# The version string the parity commit carries. It must be handed to readsb's
# Makefile wrapped in literal double quotes, exactly as its own default
# assignment does (`READSB_VERSION := "$(shell ...)"`): CFLAGS later embeds it
# as `-DMODES_READSB_VERSION=\"$(READSB_VERSION)\"`, and those inner quotes are
# what keep the spaces in one shell word when the compiler recipe runs. See the
# comment on `mkReadsbReference` in flake.nix.
READSB_VERSION_STRING := 3.16.20 wiedehopf git: 6a8287d

READSB_MAKE = $(MAKE) -C $(BUILD) \
	READSB_VERSION='"$(READSB_VERSION_STRING)"' \
	OPTIMIZE=-g \
	DISABLE_INTERACTIVE=no

# Objects the harness programs absorb through their unity build.
ABSORBED_OBJECTS := readsb.o sdr_ifile.o sdr_beast.o

PROGRAMS := $(patsubst %.c,%,$(wildcard *.c))
BINARIES := $(addprefix $(BINDIR)/,$(PROGRAMS))

.PHONY: all install

all: $(BINARIES)

$(BUILD)/.copied:
	$(if $(READSB_SRC),,$(error READSB_SRC is not set))
	rm -rf $(BUILD)
	mkdir -p $(BUILD)
	cp -r --no-preserve=mode $(READSB_SRC)/. $(BUILD)/
	touch $@

$(BUILD)/.built: $(BUILD)/.copied
	$(READSB_MAKE) readsb
	touch $@

# readsb's final CFLAGS, as make expands them. The text is meant to be parsed
# by a shell (it contains backslash-escaped and embedded double quotes), so it
# is stored verbatim and substituted into the compile recipe below.
$(BUILD)/cflags.txt: $(BUILD)/.copied
	$(READSB_MAKE) --no-print-directory --silent \
		--eval='print-cflags: ; @printf "%s\n" '"'"'$$(CFLAGS)'"'"'' print-cflags > $@

# The objects readsb links into its own binary, taken from its Makefile's
# `readsb:` rule so SDR_OBJ / COMPAT additions stay in sync.
$(BUILD)/objects.txt: $(BUILD)/.built
	$(READSB_MAKE) --no-print-directory --silent --question --print-data-base readsb \
		| sed -n 's/^readsb: //p' > $@
	test -s $@

$(BUILD)/libreadsb.a: $(BUILD)/objects.txt
	rm -f $@
	cd $(BUILD) && $(AR) rcs libreadsb.a \
		$(filter-out $(ABSORBED_OBJECTS),$(shell cat $(BUILD)/objects.txt))

HARNESS_CFLAGS = $(shell cat $(BUILD)/cflags.txt)

$(BINDIR)/%: %.c $(wildcard *.inc *.h) $(BUILD)/cflags.txt $(BUILD)/libreadsb.a
	mkdir -p $(BINDIR)
	$(CC) $(HARNESS_CFLAGS) -I$(BUILD) -I. -Wno-return-type -o $@ $< \
		$(BUILD)/libreadsb.a -pthread -lm -lrt -lzstd -lz -lncurses

install: all
	$(if $(out),,$(error out is not set))
	for p in $(PROGRAMS); do install -Dm755 $(BINDIR)/$$p $(out)/bin/$$p; done
