# Hand each argument over as it was typed
set positional-arguments := true

# List the commands
default:
    @just --list

# List these commands and every command of muninn, with what each does
help:
    @just --list
    @echo
    @nix run --no-warn-dirty .#muninn -- --help

# Build the release programs
build:
    nix develop --command bloomery build

# Run every check and test, the same gate as before a merge
check:
    nix develop --command bloomery check

# Run muninn from this code, in the folder you are in, such as: just run people
[no-cd, no-exit-message]
run *args:
    @nix run --no-warn-dirty "{{ justfile_directory() }}#muninn" -- "$@"
