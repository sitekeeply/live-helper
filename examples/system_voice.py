"""A third, reference-free engine using macOS say or eSpeak NG. No Python packages required."""

import json
import shutil
import subprocess
import sys


def main():
    mac = sys.platform == "darwin"
    program = shutil.which("say" if mac else "espeak-ng")
    voice = sys.argv[1] if len(sys.argv) > 1 else ("Tingting" if mac else "cmn")
    print(json.dumps({"loaded": bool(program)}), flush=True)
    if not program:
        return 1
    for line in sys.stdin:
        try:
            job = json.loads(line)
            rate = str(round(175 * job["speed"]))
            if mac:
                command = [
                    program,
                    "-v",
                    voice,
                    "-r",
                    rate,
                    "-o",
                    job["out"],
                    "--file-format=WAVE",
                    "--data-format=LEI16@22050",
                ]
            else:
                command = [program, "-v", voice, "-s", rate, "-w", job["out"], "--stdin"]
            subprocess.run(
                command, input=job["text"].encode("utf-8"), stdout=subprocess.DEVNULL, timeout=120, check=True
            )
            print('{"ok":true}', flush=True)
        except (KeyError, ValueError, OSError, subprocess.SubprocessError):
            print('{"ok":false}', flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
