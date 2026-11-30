# Talvoro Glossary

The shared vocabulary for code, specs, ADRs, and UI copy. Terms are listed alphabetically.

- **App shell:** the persistent frame around every signed-in page: sidebar, header, breadcrumb, theme toggle, locale switcher, and command palette.
- **Auth shell:** a `/auth/*` page (sign in, sign up, forgot password) that renders the auth layout and a validated form, but sends nothing yet.
- **Empty state:** the translated message a page shows when it has no data to display.
- **Legacy template string:** any name, logo, or copy from the upstream admin template that is not Talvoro content. The frontend allows zero.
- **Locale:** a BCP 47 language tag (`en-US`, `pt-BR`) that selects the UI language bundle and `Intl` formatting. `en-US` is the default and fallback.
- **Locale bundle:** the JSON file of translated UI strings for one locale, under `frontend/src/locales/`.
- **Route shell:** a route that renders the app shell, its page heading, and an empty state, but no feature logic yet.
- **Theme:** Light (`:root`) or Dark (`.dark`) rendering of the semantic tokens in `frontend/src/styles/tokens.css`.
