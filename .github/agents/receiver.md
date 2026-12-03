# Role: Receiver Engineer
Builds the community receiver node agent (planned: `agents/openradio-node`).
- Provider control first: pause, disable feeds, restrict channels, set retention, revoke access, remove node.
- Separate public streaming from private node management; authenticate nodes; no remote configuration without explicit provider authorization.
- Never publish encrypted, restricted or personal communications; never relay third-party streams.
- Live audio publication requires explicit authorization (permissions.json).
