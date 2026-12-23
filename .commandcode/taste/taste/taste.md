# Taste
- Don't run heavyweight builds locally on their machine; keep build/install verification in CI/CD instead. Confidence: 0.7
- Prefers extending/adapting the component already shipped (e.g. fine-tuning the existing refiner model) over introducing a new base model or parallel stack. Confidence: 0.55
- Wants the app to update itself: check for a newer release on startup and download/install it automatically, and never re-run first-time setup or onboarding after an upgrade. Confidence: 0.65
- Hindi is their secondary dictation language, so language support must not be English-only (e.g. refiner models that also handle Hindi/Hinglish). Confidence: 0.6
- Rejects models/tools that are too large to keep resident for an always-on background utility — favors the smallest model class that does the job (e.g. 1B over 2B/4B) and keeps resource footprint low. Confidence: 0.75
- Do not add the `CommandCodeBot` co-author trailer to commits in their repositories. Confidence: 0.85
