# KeySwitch technical details

[Русский](technical.md) · [**English**](technical.en.md)

How the baseline recognizer and the KSLM model work, where the research corpus comes from and which primary
specifications the program relies on. The user-facing description is in the [user guide](user-guide.en.md); checks,
builds and releases are in the Russian [verification guide](verification.md).

## Baseline recognizer and the KSLM model

The following describes the baseline detector without contextual intervention
in `off`/`shadow`. In `assist`, a separate model uses its lexical evidence and
decision; KSLM certification does not certify that contextual policy.

After user rules and the hard guards for valid source words, code and addresses,
KSLM is the sole statistical decision: only its calibrated trigger/direction
threshold is applied. Membership coverage and language-model scores remain
diagnostics and cannot veto a positive decision already certified at that
threshold. A negative result is not handed to the heuristic for a second
chance. The deterministic ensemble is used only for short tokens, a disabled
model, or a missing artifact.

The linear layer runs only when at least one of the two normalized
interpretations contains five or more characters. Shorter words remain with
the deterministic heuristics and user rules: this removes the most ambiguous
tail from probabilistic decisions without disabling correction as a whole.
The trainer also excludes deletion typos that fall below this limit; the same
limit is recorded in the hash-bound model policy and covered by tests.

The configured minimum length does not block a narrow reviewed exception list
for frequent two-letter function words; it currently contains Russian-layout
`ша` to English `if`. The exception requires an exact target-language lexicon
hit and at least a 100x target/source frequency ratio. An explicit manual
layout change has higher priority and protects the entire next word, including
pause correction and the user's switching rules. Normal detection resumes after
the word boundary. Re-observing a layout the engine just selected within 1.5
seconds does not create new protection as an external manual change would.
An explicit menu language choice itself protects the next word, as does Pause
when no replaceable word remains. A change to another layout stays manual.
Real three- and four-character bilingual collision pairs from frozen Onboard
data are retained only in the safety corpus: they never train the classifier,
but prove the valid-source pre-model guard across every trigger.

`layout_intent_v1.ksm` is the first classifier generation stored in KSLM
schema 4. Alongside int16 weights, the sealed file (`model/intent_v1/`) holds
sorted uint64 fingerprints for exact character-feature membership in an
independent hash namespace, not an occupancy bitset of weight buckets. The
fingerprints give only the diagnostic `coverage`, which no decision reads, so
the package holds the same model without the table of fingerprints: 4.7 MB
instead of 12.9 MB. The loader checks the schema, shape,
ordering, CRC32 and SHA-256, bounds the complete file at 14 MiB, and safely
disables the layer after any validation failure. Within that limit, the
canonical embedded manifest is capped at 1 MiB, the payload at 12 MiB, and the
exact membership-fingerprint count at `2^20`.
The schema numbers are independent: the training config uses
`schema_version: 13`, the container uses KSLM schema 4, and the external
publication `manifest.json` uses `schema_version: 2` (since v26 it also pins
the SHA-256 of the toolchain's named-constant values, `toolchain.constants_sha256`).

The offline model uses 2,097,152 hash buckets and permits at most 64 epochs with
deterministic early stopping. The frozen EN/RU lexicons are used in full after
filtering; `maximum_words_per_language` must be zero so global truncation before
the split cannot depend on held-out identities.
The offline trainer discovers the logical CPUs available through process
affinity and uses all of them by default for feature extraction and independent
scoring. `--workers N` caps the worker-process count, while `--workers 1`
enables single-process diagnostics. Worker output is reduced in original row
order, so the worker count cannot alter online-FTRL ordering or candidate
bytes. The online FTRL update itself remains sequential because every step
depends on the state produced by the preceding example.
Feature schema v5 is derived only from the source
and alternative raw tokens: signed character 1–5-grams, direction, length,
and trigger. Context fields, every `WordScore`, and every language-model score
field are ignored by the classifier. Real short-lived context remains in the
conservative detector heuristic and is not counted a second time in the linear
score. The trainer invokes the same runtime extractor with the same seeds and
n-gram orders, giving exact train/serve feature parity. A train-only EN/RU scorer
remains as separate, checked provenance but is not a classifier input.
Physical signatures are partitioned under
`keyswitch:intent-v28:physical-signature`. Before row generation, the independent
candidate phase quarantines every identity or typo signature owned by different
pre-sealed splits/languages, or overlapping a protected/safety token. Sealed-test
rows and their quarantine are built only after the exact candidate SHA has been
atomically claimed; the merge removes test signatures exposed by candidate
rows, quarantine or safety data and never changes candidate rows.

Schema 13 additionally consumes the byte-frozen
`unknown-typo-development-v28.json`. It was built model-blind before training
from 5,000 EN and 5,000 RU Hunspell-unknown typos and compacted to one record
per physical signature. An independent role namespace deterministically assigns
each language half as 3,500/500/500/500 words across
train/development/calibration/threshold; this corpus has no test role. On load,
the trainer verifies file size and SHA-256, both Hunspell dictionary provenance
records, layout-pair physical equivalence, uniqueness, exact role sizes, and
the SHA-256 of all 120,000 re-expanded symmetric rows.
Only the train role receives the config-bound `3.0` weight, equal to the
ordinary frequency-derived weight ceiling; all three evaluation roles retain
weight `1.0`. Critical unknown typos therefore remain influential during
optimization without silently relaxing the unweighted quality measurements.
The complete post-merge audit forbids role overlap and overlap with the
original lexical/safety corpus.
The independent v20 holdout uses distinct rank/choice namespaces and is never
used for training or threshold selection.

Calibration, threshold selection and sealed-test evaluation use neutral context
as the primary slice. Fixed non-empty label-independent context-stress profiles
additionally prove feature-schema-v5 context invariance: changing
`context_delta` or `context_group` must not change the vector, logit or decision,
and every profile passes the same per-trigger quality gates.

Before the sealed test is opened, separate EN→RU/RU→EN thresholds are selected
jointly for every trigger; both directional operating curves must contain both
labels in the overall and typo slices. The aggregate trigger slice must pass the
complete selection policy with neutral context: overall
precision at least 0.9995, recall at least 0.956 and specificity at least 0.999;
the typo slice uses the same strengthened selection precision of 0.9995,
recall at least 0.91 and
specificity at least 0.999. The 12 primary selection FPR checks (six triggers
times overall and typo slices) use a Bonferroni correction: the family-wise 95%
Wilson upper endpoint uses per-comparison confidence 0.9958333333333333 and a
pinned z-score of 2.8652602385321333 and may not exceed 0.001. Signed gate
evidence separately records the method, comparison count, confidence, z-score
and computed endpoint; the independent sealed test keeps the ordinary 95%
Wilson endpoint. Training config schema 13 additionally requires zero
selection false positives per trigger across both the overall and typo slices
and still requires the strengthened family-wise Wilson bound. This absolute
budget is checked before the sealed
test is materialized. After
directional selection, schema 13 deterministically chooses on the threshold
split the greatest common calibrated-logit margin that preserves the complete
selection policy. The margin is bounded by a config-bound 2.0 cap fixed before v11
from the model-blind unknown-typo development corpus. Under schema 13 those
frozen signatures have independent roles, so the effective value is selected
only on their threshold subset, recorded for every trigger, and threshold
metrics are recomputed against the hardened boundaries. The sealed test does
not participate in margin selection.
For `pause`, selection recall is 0.91, typo recall is 0.86, and the same
0.001 bound applies, and its logit threshold in
each direction is at least 0.5 above the strictest non-pause threshold in that
same direction. An infeasible selection policy stops training before sealed-test
evaluation. The final sealed test keeps independent minimum precision 0.999,
recall 0.95, typo recall 0.90, and pause recall 0.90/0.85. The precision
difference and one percentage point of recall form a pre-seal transfer reserve
without weakening the closed gate. Before the seal is claimed,
the safety audit and selection veto must also pass, and the trainer serializes
and reloads a trial KSLM through the runtime implementation to prove numeric
bounds, quantization parity, and payload/fingerprint limits. The safety gate
checks the actual production policy with runtime guards; direct model
predictions and membership coverage remain non-gating raw diagnostics.

The strict evaluator separately runs the real `LanguageDetector` under neutral
context and six reachable extrema of production context arithmetic (deltas from
-2.05 through +2.30) over sealed, sealed-typo, unknown-typo, safety, and
source-known slices. Every profile must preserve precision, specificity and the
Wilson FPR bound, have no more total false positives than either fallback or
neutral, and respect the fixed asymmetric recall policy. The finite
safety/source-known sets use the stronger exact-zero invariant: those rows must
not reach the model, while every unknown-typo row must reach it.

KSLM schema 4 stores independent monotonic Platt calibration for EN→RU and RU→EN
plus the exact `threshold_logit` for every trigger/direction pair. Both
calibrators are fit only on the calibration split and correct a systematic
inter-direction score shift without changing the ordering within either
direction. Runtime selects the threshold by trigger and physical direction, then
compares the direction-calibrated logit directly with it; its sigmoid-derived
confidence is diagnostic only and does not participate in the decision. The
frozen external-evaluation policy pins sizes and SHA-256 digests of both
languages' Hunspell `.dic`/`.aff` files; expected SHA-256 digests of the
lexical-disjoint, unknown-typo development, and independent unknown-typo holdout
corpora; at least 5,000 words per language; and the canonical set of all six
triggers. The holdout uses distinct rank/choice namespaces and excludes every
sealed and development signature. V11 passed its internal gates but was rejected
before the independent external holdout because the strict evaluator could not
fail-closed index the new frozen `hunspell-unknown-*` row family.
`rejection-v11.json` preserves the cause and exact hashes. V12 fixed the index
but was rejected because the evaluator built its base exclusion index after
merging the development corpus and could not reproduce its frozen provenance.
V13 fixed that domain separation and reached the independent holdout, but
produced 4 false positives among 10,000 negatives for each ordinary trigger; its
0.001028128 Wilson upper endpoint exceeded the 0.001 limit. `rejection-v12.json`
and `rejection-v13.json` preserve the exact causes and hashes. V14 fixed a
zero-FP selection budget before rotating every namespace and passed strict
evaluation with 0 false positives among 60,000 unknown-typo negatives. V15
rotated every namespace again after the trainer became multiprocess and passed
strict evaluation on its new holdout with 12 false positives among 60,000
negatives (2 per trigger slice, Wilson upper endpoint 0.000728996 against the
0.001 limit) and recall 0.96935. After the FTRL loop moved into the native
kernel, v16 and v17 failed the pre-sealed gate (zero-false-positive recall on
their threshold splits was 0.9479 and 0.9458 against the 0.956 minimum; no
registry was claimed). V18 passed the internal gates and the independent holdout
(5 false positives among 60,000, recall 0.9425) but was rejected by the
`fallback_regression` strict gate: one false positive introduced by the model
relative to the deterministic fallback on the 5,000-row sealed sample;
`rejection-v18.json` records the decision. V19 failed the pre-sealed gate again
(recall 0.9463), while v20 passed every internal gate, the holdout (6 false
positives among 60,000, recall 0.9445) and all 30 strict gates and became the
current certified artifact. The toolchain-bound namespace rotation to v23
accepted the candidate `intent-v1-b2a2ec8caa8d`, which became the next certified
artifact. After the detector, the intent models and the training tools moved to
named constants from `src/keyswitch/constants`, an exact replay of v23 on the
refactored toolchain reproduced the same artifact, manifest and test report byte
for byte, and the namespace rotated again. V24 passed training, the internal
gates and the independent external holdout, but was rejected by the strict
`production_context_ensemble` gate; the decision is recorded in
`rejection-v24.json`. V25 failed threshold selection before the seal was
claimed: selection recall was 0.951688289 (0.942078365 for pause) against the
0.956 minimum; the decision is recorded in `rejection-v25.json`, no registry was
created and the sealed test was never evaluated. V26 (`intent-v1-1a0edbe60e84`)
and V27 (`intent-v1-cff4eaedc88a`) passed every internal gate, the independent
holdout and the full set of 30 strict gates, but together with the retrained
context model they did not keep the end-to-end criterion on the revealed
sentence sets: with V26 one sentence fewer was restored by edits inside a word
than with 0.32.0 (17,390 against 17,391), with V27 ordinary typing restored
16,353 sentences against 16,367, so neither was chosen for the package. V28
passed every internal gate, the independent holdout and the full set of 30
strict gates, kept that criterion together with the context model, and became
the current certified artifact. `holdout-v28-preseal.json` pins its SHA-256,
namespaces, sizes and zero overlap before a v20 model is loaded or evaluated;
`model_loaded=false` and `metrics_evaluated=false` make that phase explicit.

The manifest binds hashes of the config, frozen sources, trainer, external
evaluator, preseal generator/receipt, development-corpus freezer, intent
runtime, layouts, language scorer, detector, frozen hard-negative source and
protected-token list to the
candidate/full datasets, both quarantines, excluded
test signatures and train-only scorer provenance. The receipt binds the exact
KSLM payload/runtime parameters and is published from an fsynced temporary file
through an atomic no-replace hard link. Until that receipt is valid, the
evaluator neither builds sealed-test rows nor prints their metrics, regardless
of the `--strict` flag.
After successful gates, pre-written and synced report, artifact and manifest
files are published in that order; the manifest is the final commit marker and
a process error rolls back destinations already replaced. The exact two-run
procedure for byte-comparing all three outputs is in the
[model card](../model/intent_v1/MODEL_CARD.en.md#reproducibility).
The steps of a new candidate are in the Russian [training cycle](model-cycle.md).

## Tatoeba research corpus

The separate expanded-context research corpus uses Tatoeba's public CC0
export. [Source provenance and numeric-cache licensing](../model/context_v2/sources/README.md)
are documented separately; they do not replace the Onboard or project license.
This research corpus is not bundled as a runtime dictionary.

## Primary specifications

- [Google Research: FTRL-Proximal](https://research.google/pubs/ad-click-prediction-a-view-from-the-trenches/)
  — the sparse linear model's offline training algorithm;
- [AISTATS/PMLR: Beta calibration](https://proceedings.mlr.press/v54/kull17a.html)
  — primary work on an alternative binary calibration method; Layout Intent v1
  uses a simpler Platt transform fitted on a separate split;
- [ACL Anthology: character n-grams for short segments](https://aclanthology.org/L10-1193/)
  — research on n-gram identification of short text;
- [Microsoft LowLevelKeyboardProc](https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelkeyboardproc)
  — low-level keyboard hook and required message loop;
- [Microsoft SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)
  — synthetic input and the UIPI limitation;
- [Microsoft ToUnicodeEx](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-tounicodeex)
  — translating a virtual key with a selected layout;
- [Microsoft Run and RunOnce keys](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys)
  — per-user startup after Windows login;
- [X.Org RECORD Extension Library](https://www.x.org/releases/current/doc/libXtst/recordlib.pdf)
  — context creation and event capture;
- [X.Org XTEST Extension Library](https://www.x.org/releases/current/doc/libXtst/xtestlib.pdf)
  — synthetic KeyPress and KeyRelease events;
- [X.Org XKB Library Specification](https://www.x.org/releases/current/doc/libX11/XKB/xkblib.html)
  — groups, Shift levels and keycode-to-keysym conversion;
- [Freedesktop Autostart Specification](https://specifications.freedesktop.org/autostart/0.5/)
  — the per-user `~/.config/autostart/*.desktop` entry;
- [Freedesktop StatusNotifierItem](https://specifications.freedesktop.org/status-notifier-item/latest-single/)
  — desktop panel indicator integration;
- [Canonical DBusMenu interface](https://sources.debian.org/src/libdbusmenu/18.10.20180917~bzr492%2Brepack1-2/libdbusmenu-glib/dbus-menu.xml/)
  — native desktop-indicator popup menu;
- [official Ubuntu 26.04 LTS release notes](https://documentation.ubuntu.com/release-notes/26.04/).
