#!/bin/bash
# keep.sh NAME: builds the CLI of the tree as it is and keeps it as ~/NAME.
cargo build -p solidcraft-cli && cp target/debug/solidcraft-cli ~/$1
