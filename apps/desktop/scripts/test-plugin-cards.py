"""Exercise trusted native UI packages on a visible Windows desktop.

Provide ffmpeg and the pinned libmpv runtime. Set SASSY_PLAYER_GALLERY_CAPTURE=1
to leave each rendered page visible for 1.8 seconds after its HWND is printed.
"""

import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from threading import Timer
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[3]
PROBE = "player::player_view::cadence_probe::probe_xemfg_cadence"


def exercise(binary, variant, package_path, name, plugin_id):
    runner = ([str(binary.resolve(strict=True))] if binary else
              ["cargo", "test", "--locked", "-p", "sassy-player", "--lib", "--"])
    bench = ROOT / "target/xe-stack-bench"
    bench.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=bench, prefix=f"{variant}-") as tmp:
        profile = Path(tmp)
        for folder in ("roaming", "local", "temp"):
            (profile / folder).mkdir()
        plugins = profile / "roaming/dev.sassyplayer.gpui-smoke-cadence/storage/plugins"
        plugins.mkdir(parents=True)
        with ZipFile(package_path) as package:
            manifest = package.read("plugin.sassyplugin.json")
            if json.loads(manifest)["id"] != plugin_id:
                raise ValueError(f"expected {plugin_id}")
            (plugins / f"{name}.sassyplugin.json").write_bytes(manifest)
            (plugins / f"{name}.wasm").write_bytes(package.read("plugin.wasm"))
            if variant != "ui-gallery":
                guide = f"skills/{name}/SKILL.md"
                (plugins / guide).parent.mkdir(parents=True)
                (plugins / guide).write_bytes(package.read(guide))
        media = profile / "test.mp4"
        subprocess.run(
            ["ffmpeg", "-nostdin", "-v", "error", "-f", "lavfi", "-i",
             "testsrc2=size=320x180:rate=24:duration=60", "-c:v", "mpeg4", str(media)],
            check=True, timeout=45,
        )
        env = dict(
            os.environ,
            APPDATA=str(profile / "roaming"),
            LOCALAPPDATA=str(profile / "local"),
            TMP=str(profile / "temp"),
            TEMP=str(profile / "temp"),
            SASSY_PLAYER_WINDOWS_SMOKE_PROFILE="cadence",
            SASSY_PLAYER_BENCH_CASE=variant,
            SASSY_PLAYER_BENCH_MEDIA=str(media),
            PATH=str(ROOT / "vendor/native/mpv/windows-x64") + os.pathsep + os.environ["PATH"],
        )
        for key in ("SASSY_PLAYER_WALL_BENCH", "SASSY_PLAYER_WALL_PREVIEW", "SASSY_PLAYER_BENCH_STREAM"):
            env.pop(key, None)
        command = [*runner, PROBE, "--exact", "--ignored", "--nocapture"]
        with subprocess.Popen(command, cwd=ROOT, env=env, stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT, text=True, encoding="utf-8",
                              errors="replace") as process:
            timer = Timer(120 if binary else 1800, process.kill)
            timer.start()
            try:
                completed = False
                for line in process.stdout:
                    print(line, end="", flush=True)
                    completed |= "test result: ok. 1 passed" in line
                code = process.wait()
                if code:
                    raise subprocess.CalledProcessError(code, command)
                if not completed:
                    raise RuntimeError(f"{variant} probe was not executed")
            finally:
                timer.cancel()


def run():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gallery", type=Path, help="UI Gallery .sassyplugin")
    parser.add_argument("--library", type=Path, help="Media Library .sassyplugin")
    parser.add_argument("--wall", type=Path, help="Multi-stream Wall .sassyplugin for SessionRow")
    parser.add_argument("--binary", type=Path, help="reuse a desktop lib test executable")
    args = parser.parse_args()
    if os.name != "nt":
        parser.error("the native UI probes require Windows")
    if not (args.gallery or args.library or args.wall):
        parser.error("select at least one package")
    for variant, package, name, plugin_id in [
        ("shelf-scroll", args.library, "media-library", "dev.sassyplayer.media.library"),
        ("ui-gallery", args.gallery, "example.ui.gallery", "example.ui.gallery"),
        ("views240", args.wall, "multi-stream-wall", "dev.sassyplayer.multi.stream.wall"),
    ]:
        if package:
            exercise(args.binary, variant, package, name, plugin_id)


if __name__ == "__main__":
    run()
