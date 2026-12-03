# Source this after scripts/bootstrap-linux.py to build against the unpacked
# libraries:  source scripts/local-env.sh [sysroot-dir]
SPEECHIFY_SYSROOT="${1:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/.build/sysroot}"
_library_dir="$SPEECHIFY_SYSROOT/usr/lib/x86_64-linux-gnu"
export PKG_CONFIG_SYSROOT_DIR="$SPEECHIFY_SYSROOT"
export PKG_CONFIG_PATH="$_library_dir/pkgconfig:$SPEECHIFY_SYSROOT/usr/share/pkgconfig:/usr/lib/x86_64-linux-gnu/pkgconfig:/usr/share/pkgconfig"
export LIBRARY_PATH="$_library_dir${LIBRARY_PATH:+:$LIBRARY_PATH}"
export LD_LIBRARY_PATH="$_library_dir${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
_include_dirs="$SPEECHIFY_SYSROOT/usr/include:$SPEECHIFY_SYSROOT/usr/include/x86_64-linux-gnu"
export C_INCLUDE_PATH="$_include_dirs${C_INCLUDE_PATH:+:$C_INCLUDE_PATH}"
export CPLUS_INCLUDE_PATH="$_include_dirs${CPLUS_INCLUDE_PATH:+:$CPLUS_INCLUDE_PATH}"
# Add the link flags once, however many times this file is sourced.
_native_link_flags="-L native=$_library_dir -C link-arg=-Wl,-rpath-link,$_library_dir"
case " ${RUSTFLAGS:-} " in
  *" $_native_link_flags "*) ;;
  *) export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }$_native_link_flags" ;;
esac
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}"
unset _library_dir _include_dirs _native_link_flags
