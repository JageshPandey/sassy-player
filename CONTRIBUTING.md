# Help improve Sassy Player

Bug reports, ideas and small fixes are welcome. Thank you!

## Report a bug

Say what you did, what happened, and what you expected. Add your Windows version
and a screenshot. Remove private details first.

## Change the code

1. Read [Build](docs/build.md) and [How it works](docs/how-it-works.md).
2. Keep the change small and clear.
3. Run the checks in [Test](docs/testing.md).
4. Say what you tested and what you did not.

## Change the text

App text is in `apps/desktop/native/src/player/locale/en-US.json`. Keep parts like
`{count}` as they are. Then run `python -X utf8 apps/desktop/scripts/verify-locales.py`.

Use short words and short sentences.

## License

Your changes are shared under GPL-3.0-only. Keep the notices in `NOTICE`.
