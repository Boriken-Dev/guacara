import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:guacara/src/core/core.dart';

/// An item of the fake library, with its values.
class FakeItem {
  FakeItem(
    this.id, {
    required this.title,
    this.kind = 'login',
    this.hosts = const [],
    required this.values,
    this.public = const {},
    this.kinds = const {},
    this.actions = const [],
    this.foreign = false,
    this.sealedFor = const [],
    List<List<String>> places = const [],
  }) : places = [...places];

  final String id;
  String title;
  final String kind;
  final List<String> hosts;
  final Map<String, String> values;

  /// The names of the fields that are public.
  final Set<String> public;

  /// A field's kind, where it is not text.
  final Map<String, String> kinds;

  final List<ItemActionsItem> actions;

  /// Whether another program made it.
  final bool foreign;

  /// Who can open it, where the vault has no key for it.
  final List<String> sealedFor;

  /// The places it sits in, by their segments.
  List<List<String>> places;
}

/// A place's text as the library writes it: `/` between names, `\/` for one inside a name.
String placeText(List<String> segments) => segments
    .map((name) => name.replaceAll('\\', '\\\\').replaceAll('/', '\\/'))
    .join('/');

/// A place's segments from its text.
List<String> placeSegments(String text) {
  final segments = <String>[];
  final name = StringBuffer();
  for (var i = 0; i < text.length; i++) {
    final c = text[i];
    if (c == '\\' &&
        i + 1 < text.length &&
        (text[i + 1] == '/' || text[i + 1] == '\\')) {
      name.write(text[++i]);
    } else if (c == '/') {
      segments.add(name.toString());
      name.clear();
    } else {
      name.write(c);
    }
  }
  segments.add(name.toString());
  return segments.where((each) => each.isNotEmpty).toList();
}

/// A library in memory, for the widget tests: no file, no store, no network.
class FakeCore implements Core {
  FakeCore();

  final rows = <String, InstanceRow>{};
  final passwords = <String, String>{};
  final items = <String, List<FakeItem>>{};

  /// Instances whose listing fails, with why.
  final listFails = <String, String>{};

  /// How many `state` calls an instance unlocked by the system takes to become unlocked.
  var systemAfter = 2;
  final _asked = <String, int>{};

  /// Every reference read, in order: one value per reveal or copy.
  final reads = <String>[];

  /// While it is not done no value comes, as from a machine that asks its person.
  Completer<void>? holdReads;

  /// The forms an unlock asks for before it is done, by instance.
  final forms = <String, Map<String, Object?>>{};

  /// Folders a vault has with nothing in them, by their segments.
  final emptyFolders = <String, List<List<String>>>{};

  /// The provider's word for a place, where it is not a folder, by its text.
  final placeKinds = <String, String>{};

  /// Instances whose store is not made yet: `set_up` with this password makes it.
  final unmade = <String>{};

  /// The settings an instance's form starts from, by name.
  final settingsOf = <String, InstanceForm>{};

  void add(
    String name, {
    String? password,
    bool system = false,
    bool unlocked = false,
    bool canWrite = true,
    bool places = false,
    bool unmade = false,
    bool relays = false,
    bool passesOn = false,
    bool passesOnKeys = false,
    int? locksIn,
    InstanceRowState? state,
    String? why,
    List<FakeItem> holds = const [],
  }) {
    if (password != null) passwords[name] = password;
    items[name] = [...holds];
    if (unmade) this.unmade.add(name);
    rows[name] = _row(
      name,
      state ?? (unlocked ? InstanceRowState.unlocked : InstanceRowState.locked),
      takesSecret: !system && !unmade,
      canWrite: canWrite,
      places: places,
      unmade: unmade,
      relays: relays,
      passesOn: passesOn,
      passesOnKeys: passesOnKeys,
      locksIn: locksIn,
      why: why,
    );
  }

  /// The form of the password that makes a store not made yet, as the file provider serves it.
  static final setUpForm = jsonDecode(
    File('../crates/guacara-app/describes/forms/action.file.set_up.json')
        .readAsStringSync(),
  ) as Map<String, Object?>;

  static InstanceRow _row(
    String name,
    InstanceRowState state, {
    bool takesSecret = true,
    bool canWrite = true,
    bool places = false,
    bool unmade = false,
    bool relays = false,
    bool passesOn = false,
    bool passesOnKeys = false,
    int? locksIn,
    String? why,
  }) => InstanceRow(
    name: name,
    provider: 'guacara_secrets_memory',
    providerName: 'Memory',
    title: 'Memory',
    state: state,
    why: why,
    takesSecret: takesSecret,
    canList: true,
    canWrite: canWrite,
    canLock: true,
    canAct: false,
    canPlace: places,
    canWritePlaces: places,
    actions: [
      if (unmade)
        InstanceRowActionsItem(
          name: 'set_up',
          title: 'Set up',
          form: setUpForm,
          needsApproval: false,
        ),
    ],
    pending: false,
    relays: relays,
    passesOn: passesOn,
    passesOnKeys: passesOnKeys,
    locksIn: locksIn,
  );

  InstanceRow _with(String name, InstanceRowState state) {
    final row = rows[name]!;
    return rows[name] = _row(
      name,
      state,
      takesSecret: row.takesSecret ?? true,
      canWrite: row.canWrite ?? true,
      places: row.canPlace ?? false,
      unmade: unmade.contains(name),
      relays: row.relays ?? false,
      passesOn: row.passesOn ?? false,
      passesOnKeys: row.passesOnKeys ?? false,
      why: row.why,
    );
  }

  Item _item(String instance, FakeItem item) => Item(
    reference: 'secret:$instance/${item.id}',
    id: item.id,
    title: item.title,
    username: item.public.contains('username') ? item.values['username'] : null,
    kind: item.kind,
    hosts: item.hosts,
    places: [
      for (final segments in item.places)
        ItemPlacesItem(text: placeText(segments), segments: segments),
    ],
    fields: [
      for (final (index, name) in item.values.keys.indexed)
        ItemFieldsItem(
          name: name,
          kind: item.kinds[name] ?? (name == 'password' ? 'password' : 'text'),
          public: item.public.contains(name),
          main: index == 0 && !item.public.contains(name),
        ),
    ],
    revision: '1',
    actions: item.actions,
    leased: false,
    foreign: item.foreign,
    sealedFor: item.sealedFor,
  );

  bool _open(String name) => rows[name]?.state == InstanceRowState.unlocked;

  (String, String, String?) _parse(String reference) {
    final rest = reference.substring('secret:'.length);
    final slash = rest.indexOf('/');
    final hash = rest.indexOf('#');
    return (
      rest.substring(0, slash),
      rest.substring(slash + 1, hash < 0 ? null : hash),
      hash < 0 ? null : rest.substring(hash + 1),
    );
  }

  @override
  Future<Config> config() async =>
      Config(path: 'fake.toml', libraries: libraries, failed: libraryFails);

  /// The provider libraries kept, and those that did not load.
  var libraries = <String>[];
  var libraryFails = <String>[];

  /// Why the next library is refused; null takes it, and `drawer` is offered from then on.
  String? libraryRefused;

  @override
  Future<InstanceSaved> addLibrary(String path) async {
    if (libraryRefused case final why?) {
      return InstanceSaved(Outcome.refused, why: why);
    }
    libraries = [...libraries, path];
    return const InstanceSaved(Outcome.done);
  }

  @override
  Future<InstanceSaved> removeLibrary(String path) async {
    libraries = [...libraries.where((each) => each != path)];
    return const InstanceSaved(Outcome.done);
  }

  static Object? _form(String name) => jsonDecode(
    File('../crates/guacara-app/describes/forms/$name.json').readAsStringSync(),
  );

  @override
  Future<List<ProviderRow>> providers() async => [
    if (libraries.isNotEmpty)
      const ProviderRow(id: 'drawer', name: 'Drawer', available: true),
    ProviderRow(
      id: 'file',
      name: 'File',
      available: true,
      settings: _form('settings.file'),
      makesStore: 'create',
    ),
    // The schema the library serves for a Bitwarden vault, so the form is the real one.
    ProviderRow(
      id: 'guacara_secrets_bitwarden',
      name: 'Bitwarden',
      available: true,
      settings: jsonDecode(
        File('../crates/guacara-app/describes/forms/settings.bitwarden.json')
            .readAsStringSync(),
      ),
    ),
    ProviderRow(
      id: 'system',
      name: 'System store',
      available: true,
      settings: _form('settings.system'),
    ),
    ProviderRow(
      id: 'remote',
      name: 'Another Guácara',
      available: true,
      settings: _form('settings.remote'),
      machine: const ProviderRowMachine(
        id: 'peer',
        address: 'address',
        certificate: 'certificate',
      ),
    ),
    const ProviderRow(
      id: 'guacara_secrets_memory',
      name: 'Memory',
      demonstration: true,
      available: true,
      settings: {
        'type': 'object',
        'properties': {
          'password': {
            'type': 'string',
            'title': 'Password',
            'x-sensitive': true,
          },
        },
      },
    ),
    // One that no part of the app names.
    ProviderRow(
      id: 'cupboard',
      name: 'A cupboard',
      available: true,
      settings: _form('settings.cupboard'),
    ),
  ];

  @override
  Future<PlacesAnswer> places(String instance) async {
    if (!_open(instance)) {
      return const PlacesAnswer(Outcome.locked, needsPerson: true);
    }
    final counts = <String, int>{};
    final segmentsOf = <String, List<String>>{};
    void note(List<String> segments, int count) {
      for (var depth = segments.length; depth > 0; depth--) {
        final at = segments.sublist(0, depth);
        final text = placeText(at);
        segmentsOf[text] = at;
        counts[text] =
            (counts[text] ?? 0) + (depth == segments.length ? count : 0);
      }
    }

    for (final item in items[instance]!) {
      for (final segments in item.places) {
        note(segments, 1);
      }
    }
    for (final segments in emptyFolders[instance] ?? const <List<String>>[]) {
      note(segments, 0);
    }
    final texts = segmentsOf.keys.toList()
      ..sort(
        (a, b) => segmentsOf[a]!
            .join('\u0000')
            .compareTo(segmentsOf[b]!.join('\u0000')),
      );
    return PlacesAnswer(
      Outcome.done,
      places: [
        for (final text in texts)
          PlaceRow(
            text: text,
            segments: segmentsOf[text],
            kind: placeKinds[text] ?? 'folder',
            writable: true,
            items: counts[text],
          ),
      ],
    );
  }

  @override
  Future<List<InstanceRow>> instances() async => rows.values.toList();

  @override
  Future<InstanceRow> state(String instance) async {
    final row = rows[instance]!;
    if (row.takesSecret == false && (_asked[instance] ?? -1) >= 0) {
      final asked = _asked[instance] = _asked[instance]! + 1;
      if (asked >= systemAfter) {
        _asked.remove(instance);
        return _with(instance, InstanceRowState.unlocked);
      }
    }
    return row;
  }

  @override
  Future<UnlockAnswer> unlock(
    String instance, {
    String? secret,
    Object? input,
  }) async {
    final row = rows[instance]!;
    if (row.takesSecret == false) {
      _asked[instance] = 0;
      return UnlockAnswer(Outcome.waiting, row: row);
    }
    if (forms.containsKey(instance) && input == null) {
      if (secret != passwords[instance]) {
        return UnlockAnswer(Outcome.refused, why: 'wrong password', row: row);
      }
      return UnlockAnswer(
        Outcome.needsInput,
        why: 'Type the code the server sent.',
        form: forms[instance],
        row: row,
      );
    }
    if (input != null || secret == passwords[instance]) {
      return UnlockAnswer(
        Outcome.done,
        row: _with(instance, InstanceRowState.unlocked),
      );
    }
    return UnlockAnswer(Outcome.refused, why: 'wrong password', row: row);
  }

  @override
  Future<InstanceRow> lock(String instance) async =>
      _with(instance, InstanceRowState.locked);

  @override
  Future<Listed> list(String instance) async {
    if (listFails[instance] case final why?) {
      return Listed(Outcome.unreachable, why: why);
    }
    if (!_open(instance)) {
      return const Listed(Outcome.locked, needsPerson: true);
    }
    return Listed(
      Outcome.done,
      items: [for (final item in items[instance]!) _item(instance, item)],
    );
  }

  FakeItem? _find(String instance, String id) =>
      items[instance]?.where((item) => item.id == id).firstOrNull;

  @override
  Future<Shown> look(String reference) async {
    final (instance, id, _) = _parse(reference);
    if (!_open(instance)) return const Shown(Outcome.locked);
    final item = _find(instance, id);
    if (item == null) return const Shown(Outcome.missing);
    return Shown(
      Outcome.done,
      item: _item(instance, item),
      public: {for (final name in item.public) name: item.values[name]!},
    );
  }

  @override
  Future<Revealed> readField(String reference) async {
    reads.add(reference);
    await holdReads?.future;
    final (instance, id, field) = _parse(reference);
    if (!_open(instance)) return const Revealed(Outcome.locked);
    final item = _find(instance, id);
    final value = item?.values[field ?? item.values.keys.first];
    if (value == null) return const Revealed(Outcome.missing);
    final totp = item!.kinds[field] == 'totp';
    return Revealed(
      Outcome.done,
      value: value,
      kind: totp ? 'totp' : null,
      expiresIn: totp ? 20 : null,
    );
  }

  @override
  Future<Wrote> write(String instance, Writing request) async {
    wrote = request;
    final list = items[instance]!;
    var item = request.item == null ? null : _find(instance, request.item!);
    if (item == null) {
      item = FakeItem(
        'new${list.length}',
        title: request.title ?? '',
        kind: request.kind ?? 'login',
        hosts: request.hosts ?? const [],
        values: {},
        public: {},
      );
      list.add(item);
    }
    if (request.title case final title?) item.title = title;
    if (request.places case final places?) {
      item.places = [for (final text in places) placeSegments(text)];
    }
    for (final field in request.fields ?? const <WritingFieldsItem>[]) {
      item.values[field.name] = field.value;
      if (field.public == true) item.public.add(field.name);
    }
    for (final name in request.drop ?? const <String>[]) {
      item.values.remove(name);
    }
    return Wrote(Outcome.done, item: item.id, revision: '2');
  }

  @override
  Future<Wrote> remove(String reference, {String? expect}) async {
    final (instance, id, _) = _parse(reference);
    items[instance]!.removeWhere((item) => item.id == id);
    return const Wrote(Outcome.done);
  }

  /// The browser link: a test changes it as a browser would.
  var link = const Browsers(on: false, paired: [], shows: 0);

  /// Each answer given to a browser's question.
  final answered = <(int, bool)>[];

  /// [link] with what is given changed; the question is kept only where [question] says it.
  Browsers linkWith({
    bool? on,
    List<BrowsersPairedItem>? paired,
    BrowsersQuestion? question,
    int? shows,
    int? changes,
  }) => link = Browsers(
    on: on ?? link.on,
    paired: paired ?? link.paired,
    question: question,
    shows: shows ?? link.shows,
    changes: changes ?? link.changes,
  );

  @override
  Future<Browsers> browsers() async => link;

  @override
  Future<Browsers> serveBrowsers(bool on) async => linkWith(on: on);

  @override
  Future<Browsers> answerBrowser(int question, bool yes) async {
    answered.add((question, yes));
    return linkWith();
  }

  final savedLogins = <(int, int)>[];

  @override
  Future<Browsers> answerBrowserSave(int question, int choice) async {
    savedLogins.add((question, choice));
    return linkWith();
  }

  @override
  Future<Browsers> forgetBrowser(String peer) async => linkWith(
    paired: [...link.paired.where((each) => each.peer != peer)],
    question: link.question,
  );

  /// Which program the browsers start, and whether this app came with the command.
  var setup = const BrowserSetup(command: '/app/bin/guacara', browsers: []);

  @override
  Future<BrowserSetup> browserSetup() async => setup;

  @override
  Future<BrowserSetup> setUpBrowsers(bool on) async => setup = BrowserSetup(
    command: setup.command,
    browsers: [if (on) startedBy(setup.command!, own: true)],
  );

  /// Chrome, which starts [program].
  static BrowserSetupBrowsersItem startedBy(
    String program, {
    bool own = false,
  }) => BrowserSetupBrowsersItem(
    browser: 'Chrome',
    program: program,
    works: true,
    own: own,
  );

  /// What the app lets others use: a test changes it as a program or a machine would.
  var shared = const Sharing(
    keys: SharingKeys(on: false),
    machines: SharingMachines(on: false),
    programs: SharingPrograms(on: false),
    web: SharingWeb(on: false),
    behind: 0,
    same: 0,
  );

  /// Why the SSH agent cannot run, when it is turned on.
  String? keysFail;

  /// Each answer given to a request, and each request refused with all of its source.
  final answeredRequests = <(int, bool)>[];
  final refusedWith = <int>[];

  /// [shared] with what is given changed; the request is kept only where [question] says it.
  Sharing sharedWith({
    SharingKeys? keys,
    SharingMachines? machines,
    SharingPrograms? programs,
    SharingWeb? web,
    SharingQuestion? question,
    int behind = 0,
    int same = 0,
  }) => shared = Sharing(
    keys: keys ?? shared.keys,
    machines: machines ?? shared.machines,
    programs: programs ?? shared.programs,
    web: web ?? shared.web,
    question: question,
    behind: behind,
    same: same,
  );

  @override
  Future<Sharing> sharing() async => shared;

  @override
  Future<Sharing> answerRequest(int request, bool yes) async {
    answeredRequests.add((request, yes));
    return sharedWith();
  }

  @override
  Future<Sharing> refuseRequests(int request) async {
    refusedWith.add(request);
    return sharedWith();
  }

  @override
  Future<InstanceSaved> serveKeys(bool on) async {
    sharedWith(
      keys: SharingKeys(
        on: on,
        at: on && keysFail == null ? '/run/fake/agent.sock' : null,
        why: on ? keysFail : null,
      ),
    );
    return const InstanceSaved(Outcome.done);
  }

  var offered = <SshKeysKeysItem>[];

  @override
  Future<List<SshKeysKeysItem>> sshKeys() async => offered;

  @override
  Future<InstanceSaved> saveSshKeys(List<SshKeysKeysItem> keys) async {
    offered = keys;
    return const InstanceSaved(Outcome.done);
  }

  /// The programs that asked, and what was allowed in an answer.
  final known = <Program>[];
  final allowed = <(int, MachineAccess, bool)>[];

  @override
  Future<Sharing> allowProgram(
    int request,
    MachineAccess access,
    bool ask,
  ) async {
    allowed.add((request, access, ask));
    return sharedWith();
  }

  @override
  Future<InstanceSaved> servePrograms(bool on) async {
    sharedWith(
      programs: SharingPrograms(on: on, at: on ? r'pipe:fake' : null),
    );
    return const InstanceSaved(Outcome.done);
  }

  @override
  Future<List<Program>> programs() async => [...known];

  @override
  Future<InstanceSaved> saveProgram(Program program) async {
    final at = known.indexWhere((each) => each.name == program.name);
    if (at < 0) return const InstanceSaved(Outcome.missing);
    known[at] = program;
    return const InstanceSaved(Outcome.done);
  }

  @override
  Future<InstanceSaved> removeProgram(String name) async {
    known.removeWhere((each) => each.name == name);
    return const InstanceSaved(Outcome.done);
  }

  var door = const Web(on: false, address: '127.0.0.1:7723');

  @override
  Future<Web> web() async => door;

  @override
  Future<InstanceSaved> serveWeb(Web web) async {
    door = web;
    final on = web.on ?? false;
    sharedWith(
      web: SharingWeb(on: on, at: on ? web.address : null),
    );
    return const InstanceSaved(Outcome.done);
  }

  @override
  Future<KeyMade> addKey(String name, MachineAccess access, bool ask) async {
    if (known.any((each) => each.name == name)) {
      return const KeyMade(
        outcome: KeyMadeOutcome.conflict,
        why: 'there is a program with that name already',
      );
    }
    known.add(
      Program(
        name: name,
        id: 'sha256:d4d4',
        access: ProgramAccess.fromDart(access.wire),
        secrets: const [],
        write: const [],
        ask: ask,
        byKey: true,
        runsPrograms: false,
      ),
    );
    return const KeyMade(outcome: KeyMadeOutcome.done, key: 'guacara_made');
  }

  String? listen;
  final paired = <Machine>[];

  @override
  Future<InstanceSaved> serveMachines(bool on, [String listen = '']) async {
    if (listen.isNotEmpty) this.listen = listen;
    sharedWith(
      machines: SharingMachines(on: on, at: on ? this.listen : null),
    );
    return const InstanceSaved(Outcome.done);
  }

  @override
  Future<KnownMachines> machines() async => KnownMachines(
    name: 'desk',
    id: 'sha256:${'5e' * 32}',
    listen: listen,
    announces: announces,
    machines: [...paired],
    serving: serving,
  );

  var serving = const Serving();

  /// The vaults more than one way leads to.
  var same = const <WaysSameItem>[];

  @override
  Future<List<WaysSameItem>> ways() async => same;

  @override
  Future<InstanceSaved> saveServing(Serving serving) async {
    this.serving = serving;
    return const InstanceSaved(Outcome.done);
  }

  var announces = false;

  @override
  Future<InstanceSaved> announceMachines(bool on) async {
    announces = on;
    return const InstanceSaved(Outcome.done);
  }

  /// What the network says, and whether it is listened to.
  var nearby = const Nearby(machines: []);
  var listensToNetwork = false;

  @override
  Future<Nearby> near(bool listen) async {
    listensToNetwork = listen;
    return listen ? nearby : const Nearby(machines: []);
  }

  @override
  Future<InstanceSaved> saveMachine(Machine machine) async {
    final at = paired.indexWhere((each) => each.name == machine.name);
    if (at < 0) return const InstanceSaved(Outcome.missing);
    paired[at] = machine;
    return const InstanceSaved(Outcome.done);
  }

  @override
  Future<InstanceSaved> removeMachine(String name) async {
    paired.removeWhere((each) => each.name == name);
    return const InstanceSaved(Outcome.done);
  }

  /// The pairing that runs, and what was asked to begin it.
  var pairs = const Pairing(step: PairingStep.none);
  PairingRequest? pairingAsked;
  var pairingsStopped = 0;

  @override
  Future<Pairing> pairMachine(PairingRequest request) async {
    pairingAsked = request;
    return pairs = Pairing(step: PairingStep.working, name: request.name);
  }

  @override
  Future<Pairing> pairing() async => pairs;

  @override
  Future<Pairing> stopPairing() async {
    pairingsStopped++;
    return pairs = const Pairing(step: PairingStep.none);
  }

  var policy = const Agents(
    reveal: [],
    run: AgentsRun.never,
    programs: [],
    acceptValues: false,
    arguments: ['mcp'],
  );

  @override
  Future<Agents> agents() async => policy;

  @override
  Future<InstanceSaved> saveAgents(Agents agents) async {
    policy = agents;
    return const InstanceSaved(Outcome.done);
  }

  /// Every action asked, with its input.
  final acted = <Acting>[];

  @override
  Future<Acted> act(String instance, Acting request) async {
    acted.add(request);
    if (request.action == 'set_up' && unmade.remove(instance)) {
      final input = request.input;
      if (input is Map && input['password'] is String) {
        passwords[instance] = input['password'] as String;
      }
      _with(instance, InstanceRowState.unlocked);
      return const Acted(Outcome.done);
    }
    return const Acted(Outcome.refused, why: 'no actions here');
  }

  @override
  Future<String> generate(Generating request) async =>
      'G' * (request.length ?? 20);

  @override
  Future<InstanceForm> instanceSettings(String name) async =>
      settingsOf[name] ??
      InstanceForm(
        name: name,
        provider: 'guacara_secrets_memory',
        settings: const {'password': '\u0001held\u0001'},
        placeholder: '\u0001held\u0001',
      );

  /// The ways to the network, by name.
  final networkWays = <String, SavingRoute>{};

  @override
  Future<Routes> routes() async => Routes(
    placeholder: '\u0001held\u0001',
    kinds: [
      const RouteKind(id: 'system', name: 'System'),
      const RouteKind(id: 'direct', name: 'Direct', ready: true),
      RouteKind(
        id: 'manual',
        name: 'Manual proxy',
        description: 'The proxy you type',
        settings: _form('route.manual'),
        references: const ['password_secret'],
      ),
    ],
    routes: [
      for (final way in networkWays.values)
        RouteRow(
          name: way.name!,
          kind: way.kind!,
          settings: way.settings,
          usedBy: [
            for (final MapEntry(:key, :value) in settingsOf.entries)
              if (value.route == way.name) key,
          ],
        ),
    ],
  );

  @override
  Future<InstanceSaved> saveRoute(SavingRoute request) async {
    networkWays.remove(request.previous);
    networkWays[request.name!] = request;
    return const InstanceSaved(Outcome.done);
  }

  @override
  Future<InstanceSaved> removeRoute(String name) async {
    networkWays.remove(name);
    return const InstanceSaved(Outcome.done);
  }

  /// What the last write was asked.
  Writing? wrote;

  /// What the last save was asked, for the instance form's test.
  SavingInstance? saved;

  @override
  Future<InstanceSaved> saveInstance(SavingInstance request) async {
    saved = request;
    final name = request.name!;
    if (!rows.containsKey(name)) add(name, password: 'x');
    return const InstanceSaved(Outcome.done);
  }

  @override
  Future<InstanceSaved> removeInstance(String name) async {
    rows.remove(name);
    return const InstanceSaved(Outcome.done);
  }

  @override
  Future<void> close() async {}
}
