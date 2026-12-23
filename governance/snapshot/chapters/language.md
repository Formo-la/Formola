# Write for the task

| ID | Scope and purpose | Acceptance |
| --- | --- | --- |
| WR-01 B | In all authored communication lead with the outcome or action. Keep words that explain state, choice, evidence or recovery for this audience. Separate product instructions, operator diagnostics, implementation detail and agent contracts. Preserve the author's selected wording and intent. Invention damages trust. | H compares the source, observed behavior and reader's next step. Reject invented motives, emotions, history, capabilities and measurements. |
| WR-02 D | Apply the editorial exclusions below to authored language. A pattern can distract or imply a claim. Keep exact quotations, user content, syntax and necessary terms intact. | M flags prose with scoped Vale rules. H reviews meaning, quoted examples, locale and exceptions. |
| WR-03 D | Fit the surface. In short posts, replies and emails use short lines and space between ideas. Avoid headings, bold labels and long lists there. Structured documents may use headings and tables. Preserve decisive constraints in either. | H reads aloud as a stranger and attempts the offered action. M checks destinations. |
| WR-04 D | Teach through one task per page. Maintain runnable examples, options and comments as interfaces change. Outdated instructions waste work. | M runs examples with pinned tools in clean fixtures. H checks assumptions, imports, setup, types, valid values, defaults and result. |
| WR-05 B | Deliver the requested result directly. Report actual verification and material gaps. Distinguish attempted, saved, sent, published and independently checked. | H matches each claim to a result or clearly labeled proposal. M checks links and blocks exposed secrets. |
| WR-06 D | Write changes for reviewers. State concrete behavior, technical reasons and actual validation. A ticket alone loses context. | M checks subject length, ending and mentions. H checks the change against the diff. |

## Choose the words

Use verbs that match what happens. "Save" means retention in a stated place. "Send" means disclosure to a named recipient. "Retry" repeats a known safe operation. "Check status" resolves uncertainty. "Cancel" stops remaining work where possible. "Undo" restores specified effects. Use one term per concept. Prefer the person's work over internal types. Write one idea per sentence with a clear subject. Restore a few words if brevity hides the actor or object.

For compact product copy start with one line in the reader's vocabulary. Explain the shortest action and consequence. Give the exact button, tested command or working link. Keep costs, permissions, transfers and irreversible effects next to the decision. Cut repeated explanations and generic promises. Identify the obvious skeptical response. Fix the missing action or misleading claim. Match the title to a demonstration of that same action. Verify publication rules at publication time.

| Before · illustrative | After · valid only for the stated behavior |
| --- | --- |
| "Transform your workflow with seamless exports." | "Keep a copy of your notes. Choose Export, then select a folder." |
| "Invalid input." | "Enter a title. Your draft is still here." |
| "Upload failed. Retry." after a lost response | "We could not confirm delivery. Check status before sending again." |
| "Your data is safe." after a local write | "Saved on this device. Delivery to your other device is unconfirmed." |
| "PR 42 done." | "The export now keeps blank rows. The round trip passed locally. Windows is untested." Add the actual review link. |

Translate the action in natural local terms. Use locale-aware counts, order, dates and direction. Give translators the control, consequence, placeholders and length constraints. Check with a fluent reviewer. Never splice translated sentence fragments by code order.

## Edit with restraint

WR-02 applies to prose written for others. The quoted patterns below are review examples.

- Avoid em and en dashes and double hyphens as punctuation. Avoid decorative arrows, emoji and typographic quotation marks in code or plain text. Keep bold labels out of running prose.
- Cut staged openings, rhetorical questions answered by the author, unprompted rebuttals, dramatic fragments and repeated endings. Avoid "not X but Y", "not just", "not only", "No X, no Y, no Z" and lists built for rhythm alone.
- Remove "seamless", "intuitive", "effortless", "game-changing", "revolutionary", "blazing", "elevate", "supercharge", "unleash", "empower", "unlock", "streamline" and "transform" as sales claims.
- Replace stock uses of "delve", "crucial", "leverage", "showcase", "tapestry", "testament", "pivotal", "vibrant", "meticulous", "landscape", "underscore", "at its core" and "in today's". Reserve "robust" for a precise technical property. Drop empty "simply", "just" and "powerful".
- Cut "Here's the thing", "Let's dive in", "Honestly?", "Real talk", "Quick note", "Heads up", "I wanted to share", "The hard part is" and "The part that matters".
- Cut "To be clear", "Don't get me wrong", "I'm not saying", "To be fair", "One might think", "This isn't about", "the real question", "what really matters", "the heart of", "fundamentally" and "in reality".
- Remove stacked hedges such as "worth noting", "keep in mind", "a few things to know" and "where it falls short". Avoid mechanical "additionally", "furthermore", "moreover", "notably", "ultimately", "serves as", "stands as", "boasts" and "whether you're".
- Cut automatic praise, eagerness, apologies and chatbot closings, including "I hope this helps", "let me know if", "feel free", "great question", "happy to answer", "in summary", "to sum up", "That's the whole point", "Simple as that" and "Let that sink in".
- Keep "under the hood", "how it's built", "step by step" and "how I tested it" in useful references outside short promotional bodies. Avoid bait and requests for shares or upvotes.

## Deliver the result

Give the artifact, requested text or exact prior option first. Reuse the person's correction. Report its effect, checks, limits and any decision still required. For urgent work give the outcome and next action. A removal report can say "Removed the obsolete link from Settings." A draft remains a draft until publication is confirmed.

Progress reports should add a finding, change, current activity or genuine blocker. Avoid unsupported estimates, internal logs and narration. Continue routine authorized work. Ask only when a missing fact, consequential choice, authority or access blocks the next action. Name the operation, reason and scope. For example, "Publishing would make this draft public. May I publish this version?" Reference protected credentials by mechanism and never include their values.

For example, during ongoing work give the reader the finding that changes what happens next. Distinguish a decision within the assignment from a change that needs new authority. At handoff name any unfinished action, who owns it and what evidence would settle it. For assignments covered by AG-05 keep restart details in the [continuation record](agents.md#size-the-handoff). A reader should understand the outcome without reconstructing earlier messages.

## Maintain a reference

Start user documentation with a task and a verified example. Prefer action headings of two to five words, sentences of 8 to 18 words and paragraphs of one to three sentences. Clarity governs exceptions. Separate internals from the task. Put setup before use and document options by type and default. Label future interfaces as specifications until examples run.

Comments explain reasons, invariants, sources and surprising constraints. Avoid personal attribution and line narration. When a file's purpose is unclear, check [ownership and cohesion](engineering.md#review-the-cost-of-change) and add a scope note where helpful. Name tests by behavior.

Use a commit subject of at most 50 characters without a closing period. For example, "Keep blank rows during export". Move detail to the body. Omit account mentions from commits and pull requests. Link a review by purpose. Explain the observed validation, including skipped checks.
