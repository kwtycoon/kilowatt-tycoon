# Company, getting started and saving

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

The home screen and local saves belong to solo play. Connected play enters an existing company. A host may create or restore one before entry. Joining the company must never buy a second lot, reset a hero or replay a tutorial transaction. The same explanations and guidance should remain available to each player.

## Home and challenges

The weekly entries below document the [isolated return check](../../v2/live/return_test.rs). The 3D and classic player menus omit weekly challenges and practice weeks.

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Classic start, Enter or Space | Campaign | Solo | Solo | Solo | Start a local run through the classic main menu. The 3D game uses the company flow below. | Start.StartGame, [Fn.main_menu_system](../../src/states/main_menu.rs) |
| Classic quit, Esc | Campaign | Solo | Solo | Solo | Exit the local app where supported. Closing a connected tab only ends that connection. | Start.Quit |
| Continue company | Campaign | Solo | Solo | Solo | Show the saved company and day. Resume its checkpoint. A connected client receives the current company instead of reading its personal save slot. | Home.Resume, Classic.Proceed, Company.Continue, [Fn.click](../../src/save/classic.rs) |
| New game | Campaign | Solo | Solo | Solo | Ask before replacing an existing company. Opening the prompt leaves the existing save intact. | Home.New, Classic.New |
| Confirm new game or restart | Campaign | Solo | Solo | Solo | Only after explicit confirmation, start local setup. Never restart the shared world from a tab. | Home.Confirm, Classic.Replace, Menu.Confirm, Company.New |
| Weekly challenge | Campaign | Solo | Solo | Solo | Show the current dated challenge, target, rules, site and personal best. Keep it separate from the company. | Home.Weekly, Week.Current |
| Browse challenge weeks | Campaign | Solo | Solo | Solo | Previous and Next browse the current event and up to four earlier weeks for practice. Observe the ends of the list. | Home.Older, Home.Newer, Week.Practice, Classic.Week |
| Start challenge or practice, Enter | Campaign | Solo | Solo | Solo | Use the selected week's setup and three-day scoring rules. An ordinary shared company must not submit a local challenge result. | Home.Play, Classic.Start, Company.Weekly |
| Explore sites | Campaign | Solo | Solo | Solo | Open the playable sample gallery. Keep the player's local company intact. | Home.Explore, Company.Explore |
| Load a sample | Campaign | Solo | Solo | Solo | Start the selected prepared site. See the site catalog for the eight choices. These presets can differ from a network fixture of the same name. | Home.Sample, Entry.Rehearsal |
| Native fleet inspection | Internal | Internal | Internal | Required | The native rendering check stages vehicles on a real lot with automatic demand disabled. | Entry.Inspection |
| Back or keep company, Esc | View | Local | Solo | Solo | Close the gallery, week selection or replacement prompt without launching it. Enter also backs out of the replacement prompt. | Home.Back, Classic.Back, [Fn.interact](../../v2/live/welcome/home.rs) |
| Back to company | Campaign | Solo | Solo | Solo | Leave the local selection flow and return to the saved company menu. | Home.Menu, Classic.Home |

## Operator setup and guidance

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Browse operator cards | Setup | Local | Gap | NET-008 | Click, arrows, Tab, Shift+Tab or 1–3. Preview the character, role, biography and perk. The shared company currently supplies a predefined operator per site. | Setup.Card, [Ui.Turn](../../v2/live/welcome.rs), [Fn.choose](../../v2/live/welcome.rs), [Fn.handle_character_selection](../../src/states/character_setup.rs), [Fn.navigate](../../v2/live/welcome.rs) |
| Next, Enter | Setup | Local | Gap | NET-008 | Advance from the chosen card to naming. Do not reuse the same key press as a name submission. | [Ui.NextButton](../../src/states/character_setup.rs), [Fn.handle_next_button](../../src/states/character_setup.rs) |
| Edit operator name | Setup | Local | Gap | NET-008 | Type, erase with Backspace or use a cycling suggestion. The first edit clears the suggestion. The field allows 20 characters. | [Fn.handle_name_input](../../src/states/character_setup.rs), [Fn.cycle_placeholder_names](../../src/states/character_setup.rs), Name.Count, Name.Tip |
| Back to operator, Esc | Setup | Local | Gap | NET-008 | Return from naming to the picker without committing a new operator. | [Ui.Back](../../v2/live/welcome.rs) |
| Start company, Enter | Setup | Write | Gap | NET-008 | Validate a nonblank trimmed name and commit the selection once. For a shared company this belongs at initial setup. A joining viewer receives that choice. | Setup.Submit, [Ui.StartButton](../../src/states/character_setup.rs), [Fn.handle_start_button](../../src/states/character_setup.rs) |
| Button styling | Internal | Internal | Internal | Required | Visual styles shared by multiple prompts. Permission follows the specific action bound to the button. | Setup.Primary, Setup.Secondary, Setup.Danger |
| Service shift, J | Setup | Solo | Solo | Solo | Where eligible at welcome, buy the prepared four-bay station and transformer with one damaged cabinet. This is a separate start choice from opening Garage during play. | [Ui.ServiceShift](../../v2/live/garage/shift.rs), [Fn.purchase](../../v2/live/garage/shift.rs) |
| Start tutorial, Enter or Space | View | Local | Gap | NET-008 | Begin the guide. The connected installer currently skips it. Shared instructions should observe the existing company and respect the current grant. | Coach.Welcome, [Ui.TutorialNextButton](../../src/ui/tutorial.rs), [Fn.handle_tutorial_buttons](../../src/ui/tutorial.rs), [Fn.update_tutorial_button_colors](../../src/ui/tutorial.rs) |
| Skip tutorial, Esc | Preferences | Local | Gap | NET-008 | Skip prompts for this player. Skipping guidance must never assign funds, equipment or work on behalf of the company. | [Ui.TutorialSkipButton](../../src/ui/tutorial.rs) |
| Guide to a marked pad | View | Read | Gap | NET-008 | Observe the first eligible installation. A Level 2 charger can operate without a transformer. | Coach.PlaceCharger |
| Guide to power | View | Read | Gap | NET-008 | Show the existing Build → Power instructions and availability of a free 2 × 2 footprint. | Coach.PlaceTransformer |
| Guide to opening | View | Read | Gap | NET-008 | Point a solo player to Start day. For a running network explain that arrivals are already live. | Coach.StartDay |
| Guide to repair | View | Read | Gap | NET-008 | Explain the red warning and soft reboot. A demonstration fault must not be injected into a real network. | Coach.FixCharger |
| Expansion lesson | Internal | Internal | Internal | Required | The model contains a site expansion step. The current 3D coach only renders the four action prompts above. | Coach.SwitchSite |
| Finish tutorial | Preferences | Local | Gap | NET-008 | Close the final instruction and remember this person's progress. Do not change another person's tutorial. | [Ui.TutorialDoneButton](../../src/ui/tutorial.rs) |

## Leaving, saving and recovery

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Resume, Esc or R where supported | Clock | Solo | Solo | Solo | Return to the local game from pause. A network menu closes locally while shared time continues. | Menu.Resume, Pause.Resume, Classic.Resume, [Fn.pause_menu_system](../../src/states/pause.rs) |
| Controls and keyboard help | View | Local | View | Required | Open the current game’s key reference. In connected play include network control and omit local time or view switches that do not apply. | Menu.Controls, [Fn.navigate](../../v2/live/menu.rs) |
| Back from help, Esc | View | Local | View | Required | Return to the same menu. Do not propagate the key to a second panel or an action in the world. | Menu.Back |
| Start a new game prompt | Campaign | Solo | Solo | Solo | Open the restart confirmation. Use the same confirmed new-game operation as Home. | Menu.Restart |
| Company menu or leave challenge | Campaign | Solo | Solo | Solo | Show the appropriate leave warning when a shift is open, a challenge is active or storage failed. Respect the existing save when returning. | Menu.Menu, Classic.Menu |
| End attempt or leave shift | Campaign | Solo | Solo | Solo | Resolve the specific leave prompt. An unfinished challenge, an unsaved run and a saved morning have different consequences. | Menu.Leave |
| Keep playing or cancel replacement | View | Local | Solo | Solo | Dismiss the confirmation without performing the proposed destructive action. | Menu.Cancel, Save.Cancel, [Fn.cancel_confirmation](../../v2/live/menu/checkpoint.rs) |
| Return from checkpoint | Campaign | Solo | Solo | Solo | Return home through the local company lifecycle, including the end of a successful day. | Save.Menu, Company.Menu |
| Save now or retry save | Campaign | Solo | Solo | Solo | Only offer a save at a valid local boundary. An open shift cannot be saved as a new morning. A protected save requires confirmation. | Save.Save, [Fn.interact](../../v2/live/menu/checkpoint.rs) |
| Replace save prompt | Campaign | Solo | Solo | Solo | Show which local save would be overwritten. Recheck the active prompt on confirmation. | Save.Replace, Classic.Overwrite |
| Write company save | Campaign | Solo | Solo | Solo | Commit the requested local save and show success or retry status. Shared persistence belongs to the host. | Classic.Save, Company.Save, [Fn.watch_build](../../src/save.rs) |
| Leave unsaved prompt | Campaign | Solo | Solo | Solo | Show a separate confirmation before losing an unsaved report or shift. | Save.Leave, Classic.Leave |
| Confirm discard | Campaign | Solo | Solo | Solo | Act on the specific confirmed loss of local progress. Never map this operation to host deletion. | Save.Discard, Classic.Discard, Company.Discard |
| Retry score save | Campaign | Solo | Solo | Solo | Retry a failed personal record write without counting the challenge twice. | Save.RetryScore, Classic.RetryScore, Company.RetryScore |
| Retry from checkpoint | Campaign | Solo | Solo | Solo | Only when local recovery permits it, reload the saved service game. A connected client must resync to the current world. | Company.RetryService |

## Character inspection

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Inspect operator model | View | Local | Gap | NET-008 | The selected operator turns automatically. Drag to turn, scroll to zoom or right-click to reset. Keep the portrait visible until the selected model is ready. Connected play skips selection and shows the assigned operator in the menu. | [Fn.inspect](../../v2/live/operators/inspection.rs), [Fn.preview](../../v2/live/operators.rs) |
