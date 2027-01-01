import argparse
import os
from pathlib import Path
import subprocess
import sys

from tools import bench


def cargo(*args: str) -> None:
    subprocess.run(["cargo", *args], check=True)


def check() -> None:
    cargo("fmt", "--check")
    cargo("clippy", "--all-targets", "--", "-D", "warnings")
    cargo("test")
    if sys.platform.startswith("linux"):
        cargo("build", "--locked")
        bench.measure_cases(Path("target/debug/lucent"), runs=1)


def main() -> None:
    parser = argparse.ArgumentParser(description="Develop Lucent")
    commands = parser.add_subparsers(required=True)
    commands.add_parser("check", help="Verify code and terminal behavior").set_defaults(run=check)
    commands.add_parser("run", help="Open notes").set_defaults(run=lambda: cargo("run"))
    bench.configure(commands.add_parser("bench", help="Measure startup and typing"))
    args = vars(parser.parse_args())
    run = args.pop("run")
    os.chdir(Path(__file__).resolve().parent)
    run(**args)


if __name__ == "__main__":
    main()
