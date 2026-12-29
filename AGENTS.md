# GoPro Studio: project rules

These apply to every AI agent and every session. Read `HANDOVER.md` before starting work.

## 1. Keep HANDOVER.md current

- Update it in the same change as the work it describes, and always before ending a session.
- Keep these up to date: status, decisions made, what was tested and how, known problems, next steps, open questions.
- Correct or remove outdated statements. It describes the present state and is not a log.
- Separate what was verified on the real camera, what was verified only on the simulated camera, and what is untested.
- Write it so that someone with no chat history can continue.

## 2. Write automated tests for every feature

- A feature is finished only when its automated tests exist and pass. Write them in the same change as the feature.
- Cover normal use, invalid input and failures: camera disconnected, busy, timing out, or rejecting a setting.
- Every bug fix gets a test that fails without the fix.
- Use unit tests for logic, integration tests against the simulated camera for camera features, and UI tests for user flows.
- The default test run must work without a camera. Tests needing the real camera are separate, run only on request, and restore any settings they change.
- Run the full default suite before calling work done, and report failures honestly. Never delete, skip or weaken a test just to make it pass.
- If something cannot be automated, list it in `HANDOVER.md` with the manual check to use instead.
- Record the test commands in `HANDOVER.md` once they exist.

## 3. Camera safety

Follow "Safety rules promised to the user" in `HANDOVER.md`. Add a test that the app cannot call the firmware update endpoints.
