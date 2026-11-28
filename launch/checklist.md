# Launch checklist

Order matters; tick as you go. The release itself is in `RELEASING.md`.

## Before launch day

- [ ] `node scripts/release/public-ready.mjs` is clean (history, headers, public files).
- [ ] Benchmarks measured on macOS and Windows, `node scripts/release/website.mjs --require-measured` passes.
- [ ] DMG installed and opened on a second macOS user; Windows installer on a clean VM; `repotailor --version` works.
- [ ] `brew install --cask` and `winget install --manifest` tried.
- [ ] Release notes read against the real behaviour of the build (no claim that the build does not keep).
- [ ] Screenshots and a short screen recording (undo, time machine, dry run) made from the release build. Check them for private repository names and paths.
- [ ] `https://repotailor.com` loads over HTTPS and `/privacy.html` is reachable.
- [ ] Issue templates and a pinned "start here" issue are in place; someone is free to answer for the first day.

## Launch day (a weekday morning, Central European time)

1. [ ] Make the repository public; publish the release draft.
2. [ ] Push the tap; submit the winget pull request.
3. [ ] Publish the website to `gh-pages`.
4. [ ] Hacker News: post `launch/hackernews.md` (a "Show HN").
5. [ ] SAP Community blog: post `launch/sap-community.md`.
6. [ ] LinkedIn: post `launch/linkedin.md`.
7. [ ] Answer every comment and issue of the first 24 hours, honestly; write down what people hit.

## After

- [ ] Collect issues into a triage list; decide the first patch release within a week.
- [ ] Note winget review feedback; resubmit if asked.
