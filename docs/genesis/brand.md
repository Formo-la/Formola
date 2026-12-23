# Formola marks and public surfaces

Use with decision 25, [product appearance](design.md), [approved claims and fallbacks](claims.md) and [publishing](hosting.md). Scope is the design system. These rules specify future assets. They confer no rights to artwork and make no release claim.

## BR-01 D · Choose the mark by context

UX-02 owns the default type and color values. UX-08 and UX-09 govern host integration and personal settings. Brand rules assign identity assets to their contexts. Use them in a way that preserves host controls, type scaling, focus, contrast and familiar window behavior. Allow native menu and title typography. Where a custom lockup cannot fit safely, use the plain product name in native text. Keep the reference lockup on the full-size board for comparison. Test substitutions at R before adopting them.

The app icon identifies Formola as an application. Inside the interface use only the thin ƒ. Keeping the two roles separate preserves the legibility of a compact formula line.

| Context | Mark and treatment |
| --- | --- |
| Dock, app switcher, installer, download, sign-in and first run | App icon. Dark is a carved ƒ in a dithered slab. The light variant is ink on paper. Verify at the smallest system size and on both backgrounds. The light icon establishes no light product palette. |
| List title area and site masthead | Formola wordmark in the reference serif. Keep one intact word, optically aligned to the surrounding type. The serif distinguishes the name and the site's equation from editing controls. No decorative serif in issue text. |
| Document and tools | Thin ƒ without a slab. The formula line uses the resolved key face. Give its mark button the name Properties. If a mark repeats a nearby name, hide the duplicate from assistive technology. |
| Site equation and hero object | Use the serif for the equation's lettering. Use the approved sign drawing for ƒ and provide its text equivalent. Instrument Serif lacks this code point in the [checked revision](research/interfaces.md). Do not rely on an accidental fallback. |
| Project avatars, repository identity and favicon | Use the application icon where the account or tab represents the app. Fit inside the actual square and circular crops. Supply a simplified, legible mark at tiny sizes. Use the product name for alternate text when meaningful. |
| People in a workspace | Initials or the chosen workspace avatar with full display name available. Offer a profile image only after review. Never present the app mark as a person's identity, fetch arbitrary avatar URLs while reading or use an avatar to authenticate someone. |

Use a one-bit ordered dither to draw bounded objects only, including the ƒ, slab and brand objects. Clip to the object's silhouette. Keep a clear undithered gap from type at every size. Never apply the dots to type, a background, navigation, text controls, photographs of people or the app surface. If dots merge into a texture, simplify the object or use the still thin mark.

## BR-02 D · Site and GitHub

Keep the site stage separate from the product shown on it. A confined glow behind the demonstration and a divider fading at both ends are the site exceptions to UI-05. They separate the demonstration from the site background. At W11 the brand owner compares the still with and without these treatments. Remove them if they compete with controls or reduce legibility. Use the dark reference for default product illustrations. Label platform adaptations accurately and preserve real system chrome and accessibility treatments in screenshots. Use the approved five tools, six statuses, actual terminal shapes and keys, and a visibly synthetic Core example. Apply the claims register to text inside every image, example, package command and call to action.

On the marketing site only, a bounded dithered ƒ may follow a pointer and an object may turn on hover. Stop on pointer exit or blur. Provide a stationary centered mark and front-facing objects for touch, keyboard, motion-off and reduced motion. Convey no information solely through movement. A single ten-second explanatory walkthrough may play once, with Play, Pause, Stop, Replay and a labeled still sequence. No autoplay with reduced motion, hidden content or a data-saving preference. Stop all movement during typing. No repeating idle animation in the product.

GitHub project pages use the same name, avatar, current examples and distribution gates. Never imply endorsement or unrestricted repository access. A connected repository may receive optional comments and checks only through the separate [EXT-03 grants](extensions.md). Show the bot identity, actual observed state and audience. Keep issue links private. A repository reader can see the post even if the underlying link is inaccessible. A README count badge is its own publication. Preview the exposed open count and freshness, name its audience, require authorization and supply a text alternative. Do not infer permission from setup, a posted comment or another publication.

## BR-03 B · Keep image audiences separate

| Artifact | Inputs and boundary |
| --- | --- |
| Export as image | Render on the device. Preview the exact visible issue card, including selected readable fields and destination, before writing. Exclude hidden fields, local paths, credentials, notifications, app chrome, other issues and file metadata that identifies a user. Save only at the chosen location. |
| Site share image | Use reviewed brand artwork and synthetic content only, with the current gate-approved wording. No workspace lookup. |
| Published issue share image | Render from the same allowed fields and revision as the approved public snapshot, on the publication origin. Show in the publish preview. Never fetch private avatars, derive extra values from the workspace or include a private URL. Apply Update, expiry, takedown and Unpublish to page and image together. Warn that third-party previews can persist. |

Use the reviewed image template and the approved field projection for public artifacts. Never transfer device fonts, preference records, system colors or accessibility settings to a publisher. Keep a local image preview faithful to the actual export and preserve a text alternative.

F. M compare source and output field inventories, scan metadata, test link and image invalidation, sample at 1× and 2×, verify ordinary and reduced motion, and diff claim text against reviewed fallbacks. H inspect icon masks, small monochrome crops, contrast, clear space, screen reader names, keyboard and touch equivalents, a disconnected repository and the public link as a stranger. Gate distribution on approved artwork, licenses, font notices and named review of the public copy.
