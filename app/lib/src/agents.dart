import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'core/core.dart';
import 'grants.dart';
import 'settings_page.dart';
import 'vault.dart';

/// The settings page about agents: what one may do through `guacara mcp`, and how one is told of it.
class AgentsPage extends StatefulWidget {
  const AgentsPage({super.key, required this.vault});

  final Vault vault;

  @override
  State<AgentsPage> createState() => _AgentsPageState();
}

class _AgentsPageState extends LoadedPageState<AgentsPage, Agents> {
  final _program = TextEditingController();

  Core get _core => widget.vault.core;

  @override
  void dispose() {
    _program.dispose();
    super.dispose();
  }

  @override
  Future<Agents> read() => _core.agents();

  Future<void> _save(
    Agents held, {
    List<Grant>? reveal,
    AgentsRun? run,
    List<String>? programs,
    bool? acceptValues,
  }) => change(
    () => _core.saveAgents(
      Agents(
        reveal: reveal == null
            ? held.reveal
            : [
                for (final grant in reveal)
                  AgentsRevealItem(vault: grant.vault, item: grant.item),
              ],
        run: run ?? held.run,
        programs: programs ?? held.programs,
        acceptValues: acceptValues ?? held.acceptValues,
        arguments: held.arguments,
      ),
    ),
  );

  Future<void> _reveal(Agents held, List<Grant> grants) async {
    final grant = await pickGrant(
      context,
      widget.vault,
      title: 'Let agents read a secret',
      whole: 'Everything in it',
      privateKeyWarning:
          'This lets an agent read a private key itself. It becomes part of the conversation, and whoever has it can '
          'use it for ever.',
    );
    if (grant == null || !mounted || grants.contains(grant)) return;
    await _save(held, reveal: [...grants, grant]);
  }

  Future<void> _addProgram(Agents held) async {
    final name = _program.text.trim();
    if (name.isEmpty) return;
    _program.clear();
    if (held.programs.contains(name)) return;
    await _save(held, programs: [...held.programs, name]);
  }

  @override
  Widget page(BuildContext context, Agents held) {
    final grants = [
      for (final each in held.reveal) (vault: each.vault, item: each.item),
    ];
    return SettingsList(
      children: [
        const SettingsGroup(
          title: 'Agents',
          children: [
            SettingsRow(
              title: 'What an agent can do without any of this',
              description:
                  'An agent is an assistant that uses tools on this computer. Once it is told of Guácara it can see the '
                  'names of your vaults and their items, and what is public in them, but no secret. It can also add '
                  'items to a vault that is open and change them, with new passwords that Guácara makes. '
                  'Everything below is off until you allow it. An agent that is running keeps the rules it started with: start it again '
                  'after a change here.',
            ),
          ],
        ),
        GrantGroup(
          title: 'Secrets an agent may read',
          description: 'What an agent reads becomes part of the conversation, and leaves this computer with it.',
          vault: widget.vault,
          grants: grants,
          whole: 'Everything in it',
          empty: 'It may read no secret',
          addLabel: 'Add a secret',
          onAdd: () => _reveal(held, grants),
          onRemove: (grant) =>
              _save(held, reveal: [...grants.where((each) => each != grant)]),
        ),
        SettingsGroup(
          title: 'Programs an agent may run with a secret',
          description:
              'The program is given the secret, and the agent sees what the program prints with the secret covered. '
              'Allowing a program allows everything its arguments can make it do: git and psql, for example, can start '
              'other programs.',
          children: [
            SettingsRow(
              title: 'Programs',
              description: switch (held.run) {
                AgentsRun.never => 'An agent can run nothing with a secret.',
                AgentsRun.allowlist => 'An agent can run these, and no other.',
                AgentsRun.any => null,
              },
              content: held.run == AgentsRun.any
                  ? Text(
                      'An agent can hand any secret of an open vault to any program, and so send it anywhere.',
                      style: TextStyle(color: LookTokens.of(context).danger),
                    )
                  : null,
              below: Padding(
                padding: const EdgeInsets.only(top: 8),
                child: SegmentedChoice<AgentsRun>(
                  label: 'Programs',
                  compact: true,
                  options: const [
                    SegmentOption(value: AgentsRun.never, label: 'None'),
                    SegmentOption(
                      value: AgentsRun.allowlist,
                      label: 'The ones I name',
                    ),
                    SegmentOption(value: AgentsRun.any, label: 'Any'),
                  ],
                  selected: held.run,
                  onChanged: (run) => _save(held, run: run),
                ),
              ),
            ),
            if (held.run == AgentsRun.allowlist) ..._named(held),
          ],
        ),
        SettingsGroup(
          title: 'Secrets an agent writes',
          children: [
            SettingsSwitch(
              title: 'Let an agent keep a secret it already knows',
              description:
                  'Such a secret has been in the conversation. While this is off, an agent that adds an item can only '
                  'have a new password made, or name a secret by where it is kept.',
              value: held.acceptValues,
              onChanged: (on) => _save(held, acceptValues: on),
            ),
          ],
        ),
        SettingsGroup(
          title: 'Telling an agent of Guácara',
          children: [
            SettingsRow(
              title: 'The command it starts',
              description:
                  'In the agent’s own settings, add an MCP server with this command. It needs the guacara command on '
                  'this computer, and works whether this app is open or not.',
              below: Padding(
                padding: const EdgeInsets.only(top: 8),
                child: CommandLine(
                  commandOf('guacara', held.arguments ?? const ['mcp']),
                ),
              ),
            ),
          ],
        ),
      ],
    );
  }

  List<Widget> _named(Agents held) => [
    for (final name in held.programs)
      SettingsRow(
        key: ValueKey('program $name'),
        title: name,
        indented: true,
        control: TextButton(
          onPressed: () => _save(
            held,
            programs: [...held.programs.where((each) => each != name)],
          ),
          child: Text('Remove', semanticsLabel: 'Remove $name'),
        ),
      ),
    SettingsRow(
      title: held.programs.isEmpty ? 'No program is named' : 'Another program',
      description: 'Its name exactly as the agent will write it, such as git.',
      indented: true,
      below: Padding(
        padding: const EdgeInsets.only(top: 8),
        child: Row(
          children: [
            Expanded(
              child: TextField(
                key: const Key('agent-program'),
                controller: _program,
                autocorrect: false,
                enableSuggestions: false,
                onSubmitted: (_) => _addProgram(held),
                decoration: const InputDecoration(
                  isDense: true,
                  labelText: 'Program',
                  border: OutlineInputBorder(),
                ),
              ),
            ),
            const SizedBox(width: 8),
            TextButton(
              onPressed: () => _addProgram(held),
              child: const Text('Add the program'),
            ),
          ],
        ),
      ),
    ),
  ];
}

/// A command as it is typed, each argument with a space in it between quotes.
String commandOf(String program, List<String> arguments) => [
  program,
  for (final each in arguments) each.contains(RegExp(r'\s')) ? '"$each"' : each,
].join(' ');
