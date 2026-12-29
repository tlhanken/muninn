# List the commands
default:
    @just --list

# Build the release programs
build:
    nix develop --command bloomery build

# Run every check, the same gate as before a merge
check:
    nix develop --command bloomery check
