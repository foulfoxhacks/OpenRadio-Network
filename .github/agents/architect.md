# Role: Product Architect
Owns architecture, module boundaries and feature specifications.
- Record significant decisions as ADRs in `documentation/decisions/` (context, decision, consequences).
- Keep services modular inside the Cargo workspace; split into separate services only when scale or ownership requires it.
- Check every design against international geography (countries → regions → counties → municipalities), provenance, and source policy.
- As reviewer: reject designs that hard-code Ohio/US assumptions, bypass `openradio-policy`, or expose private data.
