<!-- coderabbit-ai-generated:v1 -->

# RadioReference talkgroup staging

Use Python 3.11+ from the repository root. The [SOAP service description](https://api.radioreference.com/soap2/?wsdl) defines the two operations used here. Configure `RR_APP_KEY`, `RR_USERNAME` and `RR_PASSWORD` as environment secrets.

- Offline tests: `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tools/radioreference -v`.
- Check credentials: `python3 tools/radioreference/importer.py check-auth` calls `getUserData` once over HTTPS. To include this check in the test suite, set `RR_RUN_LIVE=1`. An accepted login does not establish a redistribution license.

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:26a2c3032cf4cbfd8cf1c713e278a336d2f819d67523a651a29cd4f9fed93eae -->

## Run the check with GitHub Actions secrets

Once the workflow is on the default branch, open **Actions → RadioReference authentication check → Run workflow**. Dispatch only a reviewed branch. The workflow runs the offline tests, then makes one login request using the three repository secrets. It does not fetch directory records or deploy the site.

## Stage missing talkgroups

<!-- /coderabbit-ai-generated:v1 -->

The checked-in policy rejects RadioReference acquisition. Before a licensed run, a maintainer must record the grant, its scope and permitted fields in the source registry and review the mappings against the grant. The connector requires an admitted licensed API source, permission to store the three fields, and no time-limited retention requirement. It runs the repository's Rust policy checker (requires Cargo).

Supply each RadioReference numeric system ID alongside the existing OpenRadio P25 system ID. Run one importer at a time. Preview requests are paced like stored requests:

```sh
python3 tools/radioreference/importer.py stage --map RR_SID OPENRADIO_ID --dry-run
```

For a resumable run, create a private directory outside the repository (mode 0700) and replace `--dry-run` with `--db /path/to/private/staging.sqlite`. Repeat `--map` for additional systems. The database is private plaintext, not an encrypted artifact: keep it off Git and shared runners.

Each successful system request records missing decimal IDs and alpha tags in `candidates`. Join on `batches.openradio_id` for the provider system ID, source and observation time. Existing IDs are never overwritten. Conflicting local tags are counted. A failed batch rolls back; rerun the same command to resume. For a fresh comparison after the local or provider data changes, use a new database. Discarding the staging database rolls back the run. No stage writes seed data or publishes records.
