# Speed tests

Compare two builds on the same computer. Close other apps first.

```powershell
./tools/benchmarks/windows.ps1 -Player target/release/sassy-player.exe
./tools/benchmarks/windows.ps1 -Player target/release/sassy-player.exe -Media C:\Videos\test.mp4
```

Each run opens a test window with its own data. Results go to
`target/benchmarks`. Look at start time, memory and CPU use. Use a clip longer
than 10 seconds.

`windows-effects.ps1` tests video effects, capture and export. It needs extra
effect files that do not come with the app.
