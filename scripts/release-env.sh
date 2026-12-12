# Source from the project root to keep local build paths out of public binaries.
export RUSTFLAGS="--remap-path-prefix=$HOME=/builder"
export CFLAGS="-ffile-prefix-map=$HOME=/builder"
export CXXFLAGS="$CFLAGS"
