# Community talkgroup submissions

Contributors add talkgroups they have monitored themselves, or that an official agency document
lists, through the **Talkgroup observation** issue form
(`.github/ISSUE_TEMPLATE/talkgroup-observation.yml`). Every system page links to the form with the
system prefilled. Records reach the site only after maintainer review.

## Review

1. Check that the system is right and the talkgroups are plausible for it (ID range, agencies,
   counties served).
2. Reject the issue if anything appears copied from RadioReference, Broadcastify or another
   directory whose terms restrict reuse: bulk lists matching such a directory, its formatting or
   its category names. The importer also refuses submissions that mention those directories.
3. For official-document submissions, open the linked document and confirm it lists the
   talkgroups.
4. Add the `accepted` label.

## Import

From the repository root, with the GitHub CLI signed in:

```sh
python tools/community/import_talkgroups.py --issue 123 --dry-run
python tools/community/import_talkgroups.py --issue 123
```

The importer refuses issues without the `accepted` label, without all three rights confirmations,
with an unknown system or county, an ID outside 1–65535, or a future observation date.

- New talkgroups are stored as `unverified`, with `openradio-community` provenance naming the
  contributor, the issue URL and the observation date.
- A report of the same ID and alpha tag from a different contributor adds provenance and raises
  the talkgroup to `community_confirmed`.
- A different alpha tag for a stored ID is never applied; it is printed as a conflict to resolve by
  hand. A second report from the same contributor does not count as confirmation.

Commit the changed system file with a message that references the issue, then close the issue.
Tests: `python -m unittest discover -s tools/community -p 'test_*.py'` (run in CI by `validation`).
