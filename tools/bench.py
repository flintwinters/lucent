"""Measure Lucent through a private terminal without instrumenting the editor."""

import argparse
import json
import math
import os
from pathlib import Path
import platform
import select
import statistics
import subprocess
import tempfile
import time

CASES = ("library", "text", "markdown", "large")
SIZE = (32, 100)
FRAME_END = b"\x1b[?25l"
KEYS = b"zxqjv"


def frame(fd: int, expected: bytes) -> tuple[int, int]:
    deadline = time.monotonic() + 10
    output = bytearray()
    first = 0
    while not output.endswith(FRAME_END):
        wait = deadline - time.monotonic()
        if wait <= 0 or not select.select([fd], [], [], wait)[0]:
            raise TimeoutError(f"Missing terminal frame, last bytes {output[-160:]!r}")
        data = os.read(fd, 65536)
        if not output:
            first = time.perf_counter_ns()
        if not data:
            raise RuntimeError("Lucent closed the terminal before drawing")
        output.extend(data)
    finished = time.perf_counter_ns()
    if expected not in output:
        raise RuntimeError(f"Expected {expected!r} in terminal output ending {output[-160:]!r}")
    return first, finished


def fixture(root: Path, case: str) -> Path:
    return root / (case + (".txt" if case == "text" else ".md"))


def measure(binary: Path, root: Path, case: str) -> dict[str, float]:
    import termios

    library = case == "library"
    command = [binary]
    if not library:
        command.append(fixture(root, case))
    env = dict(os.environ, TERM="xterm-256color", LUCENT_NOTES=str(root / "notes"))
    master, slave = os.openpty()
    try:
        termios.tcsetwinsize(slave, SIZE)
        started = time.perf_counter_ns()
        with subprocess.Popen(command, stdin=slave, stdout=slave, env=env) as process:
            try:
                first, ready = frame(master, b"LUCENT" if library else b"Save")
                timings = []
                for key in KEYS:
                    value = bytes([key])
                    sent = time.perf_counter_ns()
                    os.write(master, value)
                    _, drawn = frame(master, value)
                    timings.append((drawn - sent) / 1e6)
                os.write(master, b"\x11" if library else b"\x11\x11")
                if process.wait(timeout=5):
                    raise RuntimeError(f"Lucent exited with status {process.returncode}")
            finally:
                if process.poll() is None:
                    process.kill()
    finally:
        os.close(slave)
        os.close(master)
    return {
        "first_output_ms": (first - started) / 1e6,
        "startup_ms": (ready - started) / 1e6,
        "first_key_ms": timings[0],
        "typing_ms": statistics.median(timings[1:]),
    }


def summary(values: list[float]) -> dict[str, float]:
    ordered = sorted(values)
    return {name: round(value, 4) for name, value in {
        "first": values[0], "median": statistics.median(values),
        "p95": ordered[math.ceil(0.95 * len(values)) - 1], "max": ordered[-1],
    }.items()}


def positive(value: str) -> int:
    number = int(value)
    if number < 1:
        raise argparse.ArgumentTypeError("expected a positive integer")
    return number


def configure(parser: argparse.ArgumentParser) -> None:
    parser.description = "Measure launch to first frame and key to redraw in a Linux PTY."
    parser.epilog = (
        "Fixtures use 100 notes, 100 identical lines for text and Markdown, and a larger Markdown file. "
        "Times include process creation and exclude compilation and terminal graphics. "
        "Each run measures first terminal output, first complete frame (startup), "
        "first key and median redraw time for four more keys. OS caches stay enabled."
    )
    parser.add_argument("--case", choices=CASES, help="Run one workload (default all)")
    parser.add_argument("--runs", type=positive, default=20, help="Launches per workload (default 20)")
    parser.add_argument("--binary", type=lambda p: Path(p).resolve(), help="Use a prebuilt executable")
    parser.add_argument("--lines", type=positive, default=10000, help="Large Markdown lines (default 10000)")
    parser.set_defaults(run=run)


def measure_cases(binary: Path, runs: int, lines: int = 10000, case: str | None = None) -> dict:
    if not binary.is_file():
        raise SystemExit(f"Missing Lucent executable {binary}")
    cases = (case,) if case else CASES
    with tempfile.TemporaryDirectory(prefix="lucent-bench-") as directory:
        root = Path(directory)
        line = "- [ ] Review **notes** and `code` in [Lucent](notes.md).\n"
        notes = root / "notes"
        notes.mkdir()
        if "library" in cases:
            for i in range(100):
                (notes / f"note-{i:03}.md").write_text(line)
        for name in cases:
            if name != "library":
                fixture(root, name).write_text(line * (lines if name == "large" else 100))
        results = {name: [] for name in cases}
        for _ in range(runs):
            for name in cases:
                results[name].append(measure(binary, root, name))
    return {
        name: {metric: summary([row[metric] for row in rows]) for metric in rows[0]}
        for name, rows in results.items()
    }


def run(binary: Path | None, runs: int, lines: int, case: str | None) -> None:
    if platform.system() != "Linux":
        raise SystemExit("The terminal benchmark requires Linux.")
    if binary is None:
        subprocess.run(["cargo", "build", "--release", "--locked"], check=True)
        binary = Path("target/release/lucent").resolve()
    report = {
        "binary": str(binary), "machine": platform.machine(), "runs": runs,
        "terminal": {"rows": SIZE[0], "columns": SIZE[1]}, "large_lines": lines,
        "results": measure_cases(binary, runs, lines, case),
    }
    print(json.dumps(report, indent=2))
