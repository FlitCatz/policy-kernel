# Adequacy requirements

An executed test count is not requirement coverage. The adopted policy names
requirements, and evidence maps those IDs to tests that actually executed.

## Empty policy and negative cases

Direct core evaluation reports `PK-ADEQ-POLICY-EMPTY`, regardless of whether
evidence exists or reports positive counts. Missing evidence also reports
`PK-ADEQ-MISSING`; the existing pre-merge missing-evidence guard is unchanged.
Policy defects produce an inconclusive result unless another failure blocks it.

Every declared or claimed negative ID must occur in the policy's
`changed_behavior_ids`, and its `changed_behaviors` mapping must name executed
test IDs. Merely listing `negative_case_ids` is not coverage. Required mappings
cannot be omitted. IDs must be nonblank and unique within each policy list,
negative evidence list, mapping list and mapping's test list. Reusing a test for
different requirements is permitted; repeating a test within one mapping is not.
Counts must agree with unique executed IDs and remain nonzero.

Report adapters supply normalized test IDs for requirement mappings. Retain
the raw reports and submit mappings for the execution being evaluated. Native
scope evaluation checks those mappings against the independently approved
requirements. See [Native Contracts v1](native-contracts-v1.md).

## Historical core regression

The frozen `tests/fixtures/legacy/sensor-missing.json` still parses unchanged.
Its historical `PK-SENSOR-001` expectation was Inconclusive for a missing sensor;
the new evaluator additionally blocks its unmapped negative name. The legacy
regression explicitly checks this change without editing the historical matrix.
Current synthetic pre-merge fixtures include negative mappings and refreshed
bindings so their unrelated gates remain testable.

## Ownership and evidence limits

The slice owner maintains its requirement catalog; the captain owns business
requirements and reviews list shrinkage separately. The kernel cannot discover
a requirement removed from both an adopted policy and its external catalog.
Removing only its evidence mapping fails. Consumer-specific catalog rules belong to the consumer-owned harness; see the
[TJERP ownership pointer](tjerp-adoption.md) for its historical pilot boundary.

Local observations remain LocalUntrusted and may only be described as **local
scope satisfied** when the declared scope is actually satisfied. These checks
do not authorize a protected merge, production promotion or Trusted evidence.
