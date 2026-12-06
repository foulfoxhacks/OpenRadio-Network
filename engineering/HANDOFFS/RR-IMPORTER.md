<!-- coderabbit-ai-generated:v1 -->

# RadioReference importer handoff

## Task ID
RR-IMPORTER

## Agent role
Connector implementation and QA.

## Objective
Reconstruct the missing importer and its credential test.

## Repository inspection findings
The registry declares three fields for RadioReference, with authorization pending and storage disabled. No prior importer was present.

## Files created or modified
`tools/radioreference/{importer.py,test_importer.py,README.md}` and this report.

## Implementation details
HTTPS SOAP login check and per-system P25 talkgroup staging with a private SQLite checkpoint. A provider system ID must be mapped explicitly to a local system ID. The connector preserves existing tags and runs admission checks before fetching directory records.

## Commands executed
From the root: `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tools/radioreference -v`, `python3 tools/radioreference/importer.py check-auth`, and `python3 tools/radioreference/importer.py stage --map 1 fixture --dry-run`.

## Tests and actual results
Nine offline tests passed. One opt-in credential test skipped. Direct login check: missing sandbox secrets. Staging correctly refused the current registry.

## Failures and unresolved issues
An initial rollback test failed because fixture setup was part of the transaction; the corrected test passed. Live account behavior remains unverified. This connector stages talkgroups only, with no publisher.

## Security and licensing observations
No secrets, acquired data or authorization exceptions were added.

## Follow-up work
Configure the three sandbox secrets to run the live test. Review the source grant before acquisition.

## Recommended next agent
Maintainer for live credential and source grant review.
