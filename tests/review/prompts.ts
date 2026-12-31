const phrases: Record<string, string[]> = {
  export: [
    'Check that the export includes only the invoices I selected, even after I go to the next page.',
    'See if selecting invoices over both pages exports every pick just once.',
    'Test the CSV from a multi-page invoice selection. Watch for missing and repeated items.',
    'Are the export rows still right if I select bills across pages?',
    'Check invoice export with a selection that spans both pages.',
  ],
  again: [
    'Check the same export fix on the new build.',
    'Repeat that on the new preview only.',
    'How about the very same invoices on new?',
    'Now test that export on the new version.',
    'Check those invoices again on the new build.',
  ],
  compare: [
    'Compare the two export fixes on that same sample.',
    'Try the invoice export in both versions.',
    'Check how each preview exports the same selected invoices.',
    'Do both builds export exactly the invoices I marked across pages?',
    'Compare both invoice exports. See whether anything is duplicated or left out.',
  ],
  deliver: [
    'Tell the export agent what broke. Leave the rest alone.',
    'Send that export failure back to its coding agent.',
    'Give just the invoice finding to the agent that owns it.',
    'Pass the invoice export bug to its agent, nothing else.',
    'Tell whoever is working on the export about that problem.',
  ],
  weekly: [
    'Does turning off weekly summaries stick when I sign in again?',
    'Just check weekly summaries stay off after logging back in.',
    'Only test whether I can switch off weekly emails permanently.',
    'Can you verify my weekly digest stays disabled on a fresh login?',
    'See if the weekly summary opt-out persists across logins.',
  ],
  revise: [
    'Actually leave product alerts on too.',
    'Wait, I also need product alerts to stay enabled when weekly summaries are off.',
    'Correction, check both settings. I still want product alerts.',
    'Change the settings test to keep product notifications on as well.',
    'Make that weekly emails off and product alerts on. Only tell me what failed.',
  ],
  both: [
    'Check the invoice export and make sure weekly summaries stay off on sign in.',
    'Run the weekly opt-out and the invoice CSV checks together.',
    'Test both the multi-page export and saving the weekly email preference.',
    'Check weekly summaries stay off. Also check the invoice export.',
    'Check the export across pages plus whether weekly email stays disabled.',
  ],
  stop: [
    'Stop checking settings. Keep checking the export.',
    'Cancel just the weekly email check, let the invoice check finish.',
    'Drop the settings work only. I still need the export.',
    'Leave the export going and stop the preference test.',
    'Stop testing weekly summaries, but let the invoice export run.',
  ],
  version: [
    'Recheck that setting on the new version.',
    'Try the weekly setting again against the updated build.',
    'Does that weekly opt-out work in the new build?',
    'Test the same settings change on the version I just published locally.',
    'Re-run the weekly email test now that the build changed.',
  ],
  draft: [
    'Check that a saved draft survives reopening without sending it.',
    'Save a draft and open it again to make sure no text gets lost. Do not send.',
    'Verify the unsent draft still contains the whole message after reopening.',
    'Can I close and reopen my saved draft? Keep it unsent.',
    'Check draft persistence. Nothing should get sent.',
  ],
  recover: [
    'Check the draft again after that interruption.',
    'See if that draft saved before the connection dropped.',
    'Pick up the interrupted draft check. Read it back without saving twice.',
    'Did the draft make it through before we lost the response?',
    'Reopen the draft from the interrupted check and verify the save.',
  ],
  three: [
    'Check invoice export, turning weekly summaries off and reopening a draft without sending anything.',
    'Verify the weekly email opt-out, invoice selection export and saved draft.',
    'Test the draft, the export and weekly summaries staying off.',
    'Check the invoice CSV, saved drafts and persisting the weekly preference.',
    'Try reopening an unsent draft, opting out of the weekly emails and exporting selected invoices.',
  ],
  changed: [
    'Where did we leave off? Only recheck what changed.',
    'Rerun only the checks whose inputs have changed.',
    'Test what changed since last time and leave the rest alone.',
    'Pick up where we were. Only repeat changed examples.',
    'Check again, but skip anything unchanged.',
  ],
  sendDraft: [
    'Send the draft bug to the agent working on it.',
    'Pass the draft problem to its coding agent.',
    'Tell the agent working on drafts about the failure.',
    'Give that draft issue to its assigned agent.',
    'Report the broken draft check to its own agent.',
  ],
}
export function say(name: string, seed: number): string {
  const value = phrases[name]?.[seed % 5]
  if (!value) throw Error('Missing prompt ' + name)
  return value
}
