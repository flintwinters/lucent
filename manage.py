import argparse
import subprocess

parser = argparse.ArgumentParser(description="Develop Lucent")
commands = parser.add_subparsers(required=True)
commands.add_parser("check", help="Verify formatting, lint and test").set_defaults(
    steps=[["fmt", "--check"], ["clippy", "--all-targets", "--", "-D", "warnings"], ["test"]]
)
commands.add_parser("run", help="Open notes").set_defaults(steps=[["run"]])
for step in parser.parse_args().steps:
    subprocess.run(["cargo", *step], check=True)
