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
  final _variable = TextEditingController();

  Core get _core => widget.vault.core;

  @override
  void dispose() {
    _program.dispose();
    _variable.dispose();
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
    List<String>? variables,
    List<Grant>? write,
    bool? hosts,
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
        variables: variables ?? held.variables,
        write: write == null
            ? held.write
            : [
                for (final grant in write)
                  AgentsWriteItem(vault: grant.vault, item: grant.item),
              ],
        hosts: hosts ?? held.hosts,
        arguments: held.arguments,
        command: held.command,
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

  Future<void> _write(Agents held, List<Grant> grants) async {
    final grant = await pickGrant(
      context,
      widget.vault,
      title: 'Let agents write',
      whole: 'Everything in it, and new items',
      ownOnly: true,
    );
    if (grant == null || !mounted || grants.contains(grant)) return;
    await _save(held, write: [...grants, grant]);
  }

  @override
  Widget page(BuildContext context, Agents held) {
    final grants = [
      for (final each in held.reveal) (vault: each.vault, item: each.item),
    ];
    final writes = [
      for (final each in held.write ?? const <AgentsWriteItem>[])
        (vault: each.vault, item: each.item),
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
                  'names of your vaults and their items, and what is public in them, but no secret. It can '
                  'change nothing and run nothing. Everything below is off until you allow it. '
                  'An agent that is running keeps the rules it started with: start it again '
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
              'Allowing a program allows everything it can be told to do, and many can start other programs or send '
              'the secret away. The safest is a script of your own that does one thing.',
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
        GrantGroup(
          title: 'Where an agent may write',
          description:
              'In a whole vault it may add items and change every one; a single item it may only change. Whoever uses '
              'that item afterwards, a browser or another machine too, gets what the agent wrote.',
          vault: widget.vault,
          grants: writes,
          whole: 'Everything in it, and new items',
          empty: 'It may write nowhere',
          addLabel: 'Add a place',
          onAdd: () => _write(held, writes),
          onRemove: (grant) =>
              _save(held, write: [...writes.where((each) => each != grant)]),
        ),
        SettingsGroup(
          title: 'What an agent may write',
          children: [
            SettingsSwitch(
              title: 'Let an agent say which sites a login is for',
              description:
                  'The browser extension offers a login on the sites it is saved for. An agent that may change them '
                  'can have a password offered to another site.',
              value: held.hosts ?? false,
              onChanged: (on) => _save(held, hosts: on),
            ),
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
                  'In the agent’s own settings, add an MCP server with this command. It works whether this app is open '
                  'or not${held.command == null ? ', and needs the guacara command on this computer' : ''}.',
              below: Padding(
                padding: const EdgeInsets.only(top: 8),
                child: CommandLine(
                  commandOf(
                    held.command ?? 'guacara',
                    held.arguments ?? const ['mcp'],
                  ),
                ),
              ),
            ),
          ],
        ),
      ],
    );
  }

  List<Widget> _named(Agents held) => [
    ..._names(
      of: 'program',
      names: held.programs,
      typed: _program,
      none: 'No program is named',
      another: 'Another program',
      about: 'Its name exactly as the agent will write it, such as backup-lab, or its whole path.',
      label: 'Program',
      add: 'Add the program',
      save: (names) => _save(held, programs: names),
    ),
    ..._names(
      of: 'variable',
      names: held.variables ?? const [],
      typed: _variable,
      none: 'No variable is named',
      another: 'Another variable',
      about:
          'An environment variable the agent may set for these programs, such as BACKUP_PASSWORD. One that says what a '
          'program loads, such as PATH, lets the agent run what it likes.',
      label: 'Variable',
      add: 'Add the variable',
      save: (names) => _save(held, variables: names),
    ),
  ];

  /// The names of one list, each with its Remove, and a field for another.
  List<Widget> _names({
    required String of,
    required List<String> names,
    required TextEditingController typed,
    required String none,
    required String another,
    required String about,
    required String label,
    required String add,
    required Future<void> Function(List<String> names) save,
  }) {
    void keep() {
      final name = typed.text.trim();
      if (name.isEmpty) return;
      typed.clear();
      if (!names.contains(name)) save([...names, name]);
    }

    return [
      for (final name in names)
        SettingsRow(
          key: ValueKey('$of $name'),
          title: name,
          indented: true,
          control: TextButton(
            onPressed: () => save([...names.where((each) => each != name)]),
            child: Text('Remove', semanticsLabel: 'Remove $name'),
          ),
        ),
      SettingsRow(
        title: names.isEmpty ? none : another,
        description: about,
        indented: true,
        below: Padding(
          padding: const EdgeInsets.only(top: 8),
          child: Row(
            children: [
              Expanded(
                child: TextField(
                  key: Key('agent-$of'),
                  controller: typed,
                  autocorrect: false,
                  enableSuggestions: false,
                  onSubmitted: (_) => keep(),
                  decoration: InputDecoration(
                    isDense: true,
                    labelText: label,
                    border: const OutlineInputBorder(),
                  ),
                ),
              ),
              const SizedBox(width: 8),
              TextButton(onPressed: keep, child: Text(add)),
            ],
          ),
        ),
      ),
    ];
  }
}

/// A command as it is typed, each argument with a space in it between quotes.
String commandOf(String program, List<String> arguments) => [
  for (final each in [program, ...arguments])
    each.contains(RegExp(r'\s')) ? '"$each"' : each,
].join(' ');
