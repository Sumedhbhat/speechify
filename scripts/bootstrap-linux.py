#!/usr/bin/env python3
import concurrent.futures
import pathlib
import shutil
import subprocess
import sys

PACKAGES = [
    "libwebkit2gtk-4.1-dev",
    "libgtk-3-dev",
    "libasound2-dev",
    "libayatana-appindicator3-dev",
    "librsvg2-dev",
    "libxdo-dev",
    "libx11-dev",
    "libxtst-dev",
    "libxi-dev",
]


def main() -> int:
    root = pathlib.Path(__file__).resolve().parents[1]
    sysroot = pathlib.Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else root / ".build" / "sysroot"
    download_directory = sysroot.parent / "debs"
    shutil.rmtree(download_directory, ignore_errors=True)
    download_directory.mkdir(parents=True, exist_ok=True)
    sysroot.mkdir(parents=True, exist_ok=True)
    install_plan = subprocess.check_output(["apt-get", "-s", "install", "--no-install-recommends", *PACKAGES], text=True)
    planned_packages = [line.split()[1] for line in install_plan.splitlines() if line.startswith("Inst ")]
    # apt-get -s install omits packages already installed here, but the sysroot still needs them.
    names = sorted(set(planned_packages) | set(PACKAGES))

    def fetch(name: str) -> None:
        subprocess.run(["apt-get", "download", name], cwd=download_directory, check=True, stdout=subprocess.DEVNULL)

    with concurrent.futures.ThreadPoolExecutor(max_workers=6) as pool:
        list(pool.map(fetch, names))
    for package_file in sorted(download_directory.glob("*.deb")):
        subprocess.run(["dpkg-deb", "-x", str(package_file), str(sysroot)], check=True)
    system = pathlib.Path("/usr/lib/x86_64-linux-gnu")
    repaired = 0
    for link in (sysroot / "usr/lib/x86_64-linux-gnu").glob("*.so*"):
        if link.is_symlink() and not link.exists():
            target = system / pathlib.Path(link.readlink()).name
            if target.exists():
                link.unlink()
                link.symlink_to(target)
                repaired += 1
    print(f"Extracted {len(names)} packages into {sysroot} ({repaired} links to system libraries)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
