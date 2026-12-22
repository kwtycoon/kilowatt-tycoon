"""Generate the simulator surface from the shared Rust JSON Schema. No Maven runtime dependencies."""

from html import escape
import json
from pathlib import Path
import re
import sys
from textwrap import indent

SCHEMA = json.loads((Path(__file__).resolve().parents[3] / "spec/embedding.schema.json").read_text())
DEFINITIONS = SCHEMA["definitions"]
CONTRACT = SCHEMA["x-kwt"]
OUTPUT = Path(sys.argv[1]) / "com/kwtycoon/contract"
PENDING = {
    "Operation", "EventBatch", "NetworkClock", "InstalledCharger", "ActiveFault", "CommandOutcome",
    "SiteConfig", "CampaignLocation", "BusinessReport", "PollResponse", "ScheduledFault", "ControlRequest",
    "CursorError", "OfflineReason", "OcppAdmission", "OcppVersion", "OcpiConfig", "OcpiRequest",
    "OcpiResponse", "OcpiOutbound", "OcpiTokenIdentity", "OpenAdrConfig", "OpenAdrOutbound",
    "OcpiCommandResponse", "OcpiCommandResult", "OcpiChargingPreferencesResponse", "OcpiSession", "OcpiCdr", "OcpiTariff",
    "OcpiLocation", "OcpiStartSession", "OcpiActiveChargingProfile", "OcpiChargingPreferences",
    "Scenario", "ArrivalRefusal", "FaultRefusal", "RepairRefusal", "FaultEntry", "VehicleSpec", "ReturnVisit",
}
# Plain values in Java.
INLINED = {"NetworkId", "SiteId"}
# The game page's own requests. Players.poll passes them through as JSON.
SKIPPED = {
    "Batch", "Submission", "Intent", "GameCommand", "Action", "Order", "PlayerInput",
    "BuildTool", "Kit", "RackOffer", "RackWork", "StrategyControl", "UpgradeId", "Wiring",
}
# Bodies of tagged variants, emitted as records inside the union.
NESTED = set()
BOXED = {"boolean": "Boolean", "long": "Long", "int": "Integer", "double": "Double"}
HEADER = "// Generated from spec/embedding.schema.json. Do not edit."


def pascal(name):
    return "".join(word[0].upper() + word[1:] for word in name.split("_"))


def camel(name):
    first, *rest = name.split("_")
    return first + "".join(pascal(word) for word in rest)


def constant(name):
    name = {"SoC": "SOC", "chargingprofiles": "CHARGING_PROFILES"}.get(name, name).replace(".", "_")
    name = re.sub(r"(?<=[A-Z])(?=[A-Z][a-z])", "_", name)
    return re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "_", name).upper()


def doc(schema, parameters=None):
    lines = [" ".join(schema.get("description", "").split())]
    for field, description in (parameters or {}).items():
        if description:
            lines.append(f"@param {field} " + " ".join(description.split()))
    content = "".join(f" * {escape(line, quote=False)}\n" for line in lines if line)
    return "/**\n" + content + " */\n" if content else ""


def emit(name, source):
    path = OUTPUT / (name + ".java")
    text = HEADER + "\npackage com.kwtycoon.contract;\n\n" + source + "\n"
    if not path.exists() or path.read_text(encoding="utf-8") != text:
        path.write_text(text, encoding="utf-8")


def literals(schema):
    if "enum" in schema:
        return schema["enum"]
    if "const" in schema:
        return [schema["const"]]
    if "oneOf" in schema:
        return [value for item in schema["oneOf"] for value in literals(item)]
    raise ValueError(f"Unsupported enum shape {schema}")


def enumeration(name, schema, interfaces="WireValue"):
    values = literals(schema)
    args = {v: [json.dumps(v)] for v in values}
    fields = {"wireName": "String"}
    if name == "OcppVersion":
        versions = CONTRACT["ocpp"]
        assert [v["protocol"] for v in versions] == values
        args = {v["name"]: args[v["protocol"]] for v in versions}
        values = list(args)
        fields.update(actions="java.util.Set<OcppAction>", hostActions="java.util.Set<OcppAction>")
        for version in versions:
            for key in ("actions", "host_actions"):
                choices = ",\n            ".join("OcppAction." + constant(a) for a in version[key])
                args[version["name"]].append(f"java.util.Set.of(\n            {choices})")
    if name == "CampaignLocation":
        fields.update(displayName="String", layouts="java.util.List<Layout>")
        locations = CONTRACT["campaign_locations"]
        assert [entry["id"] for entry in locations] == values
        for location in locations:
            layouts = ", ".join("Layout." + constant(v) for v in location["layouts"])
            args[location["id"]] += [json.dumps(location["name"]), f"java.util.List.of({layouts})"]
    entries = ",\n    ".join(f"{constant(v)}({', '.join(args[v])})" for v in values)
    declarations = "\n".join(f"    private final {t} {n};" for n, t in fields.items())
    params = ", ".join(f"{t} {n}" for n, t in fields.items())
    init = "\n".join(f"        this.{n} = {n};" for n in fields)
    access = "\n".join(f"    public {t} {n}() {{ return {n}; }}" for n, t in fields.items())
    return doc(schema) + f"""public enum {name} implements {interfaces} {{
    {entries};

{declarations}

    {name}({params}) {{
{init}
    }}

{access}

    public static {name} fromWireName(String value) {{
        return WireValue.parse({name}.class, value);
    }}
}}"""


def java_type(schema):
    if "$ref" in schema:
        name = schema["$ref"].split("/")[-1]
        if name in INLINED:
            return java_type(DEFINITIONS[name])
        PENDING.add(name)
        return name
    if "allOf" in schema:
        [inner] = schema["allOf"]
        return java_type(inner)
    if "anyOf" in schema:
        [inner, null] = schema["anyOf"]
        assert null == {"type": "null"}
        return java_type(inner)
    if schema == {} or schema == {"default": None}:
        return "JsonBody"
    kind = schema["type"]
    if isinstance(kind, list):
        [kind, null] = kind
        assert null == "null"
    if kind == "array":
        fields = schema["items"]
        if isinstance(fields, list):
            pair = tuple(map(java_type, fields))
            return {("int", "int"): "Pad", ("ConnectorId", "ConnectorStandard"): "Connector"}[pair]
        item = java_type(fields)
        return f"java.util.List<{BOXED.get(item, item)}>"
    if kind == "integer":
        return "int" if schema.get("format") in ("int32", "uint16", "uint8") else "long"
    if kind == "object":
        if "patternProperties" in schema:
            [(pattern, item)] = schema["patternProperties"].items()
            assert pattern == r"^\d+$"
            return f"java.util.Map<Long, {java_type(item)}>"
        return f"java.util.Map<String, {java_type(schema['additionalProperties'])}>"
    if schema.get("format") == "date-time":
        return "java.time.Instant"
    return {"string": "String", "number": "double", "boolean": "boolean"}[kind]


def record(name, schema, union=None):
    properties = schema["properties"]
    required = schema.get("required", [])
    # Keep constructor parameters in Rust order, then append omissible fields.
    keys = [k for k in [*required, *sorted(properties.keys() - set(required))] if not (union and k == "kind")]
    fields = {}
    descriptions = {}
    checks = []
    for key in keys:
        prop = {} if properties[key] is True else properties[key]
        field = camel(key)
        kind = java_type(prop)
        if name == "OpenAdrOutbound" and field == "path":
            kind = "OpenAdrPath"
        optional = key not in required or "null" in prop.get("type", []) or "anyOf" in prop
        descriptions[field] = prop.get("description", "")
        if optional:
            kind = BOXED.get(kind, kind)
            descriptions[field] += " May be null."
        guard = f"{field} != null && " if optional else ""
        if kind in ("double", "Double"):
            checks.append(f'if ({guard}!Double.isFinite({field})) throw new IllegalArgumentException("{field} must be finite");')
        if prop.get("minimum") == 0 or prop.get("$ref") == "#/definitions/SiteId":
            checks.append(f'if ({guard}{field} < 0) throw new IllegalArgumentException("{field} cannot be negative");')
        if kind.startswith(("java.util.List", "java.util.Map")):
            prefix = f"if ({field} != null) " if optional else ""
            collection = kind.split("<")[0]
            checks.append(f"{prefix}{field} = {collection}.copyOf({field});")
        elif not optional and kind not in BOXED:
            checks.append(f'java.util.Objects.requireNonNull({field}, "{field}");')
        fields[field] = kind

    def params(names):
        return ", ".join(f"{fields[n]} {n}" for n in names)

    code = doc(schema, descriptions) + f"public record {name}({params(fields)})"
    if union:
        code += f" implements {union}"
    body = []
    if checks:
        body.append(f"public {name} {{\n" + indent("\n".join(checks), "    ") + "\n}")
    if union:
        body.append(f"public Kind kind() {{ return Kind.{constant(name)}; }}")
    if name in ("SiteConfig", "Arrival", "TrafficSettings", "Scenario", "OcpiConfig", "OcpiRequest",
                "OcpiTokenIdentity", "OcpiQuery", "OpenAdrConfig"):
        mandatory = [camel(k) for k in required]
        defaults = ", ".join(n if n in mandatory else "null" for n in fields)
        body.append(f"public {name}({params(mandatory)}) {{\n    this({defaults});\n}}")
        for field in list(fields)[len(mandatory):]:
            args = ", ".join("value" if n == field else n for n in fields)
            method = field[0].upper() + field[1:]
            kind = next((k for k, v in BOXED.items() if v == fields[field]), fields[field])
            body.append(f"public {name} with{method}({kind} value) {{\n    return new {name}({args});\n}}")
    if name == "CommandOutcome":
        body.append("""/**
 * The reason as a named refusal, or empty without one. Pass the type named by the call.
 * @throws IllegalArgumentException if the reason is not in that type
 */
public <E extends Enum<E> & Refusal> java.util.Optional<E> refusal(Class<E> type) {
    return java.util.Optional.ofNullable(reason).map(value -> WireValue.parse(type, value));
}""")
    if name == "OcpiRequest":
        body.append("""public static OcpiRequest get(OcpiModule module) {
    return new OcpiRequest(OcpiMethod.GET, module.wireName());
}""")
        body.append("""public static OcpiRequest command(OcpiCommand command, String requestId, String json) {
    String path = OcpiModule.COMMANDS.wireName() + "/" + command.wireName();
    return new OcpiRequest(OcpiMethod.POST, path).withRequestId(requestId).withBody(new JsonBody(json));
}""")
    return code + " {\n" + indent("\n\n".join(body), "    ") + "\n}" if body else code + " {}"


def union(name, schema):
    variants, records = [], []
    for item in schema["oneOf"]:
        if name == "Operation":
            tag = item["properties"]["kind"]["const"]
            shape = item
        else:  # Transition uses Serde's external tag.
            [(tag, shape)] = item["properties"].items()
            if "$ref" in shape:
                definition = shape["$ref"].split("/")[-1]
                NESTED.add(definition)
                shape = DEFINITIONS[definition]
        variant = pascal(tag)
        variants.append(f'{constant(tag)}("{tag}", {variant}.class)')
        records.append(record(variant, shape, name))
    entries = ",\n        ".join(variants)
    return doc(schema) + f"""public sealed interface {name} {{
    Kind kind();

    enum Kind implements WireValue {{
        {entries};

        private final String wireName;
        private final Class<? extends {name}> model;

        Kind(String wireName, Class<? extends {name}> model) {{
            this.wireName = wireName;
            this.model = model;
        }}

        public String wireName() {{ return wireName; }}
        public Class<? extends {name}> model() {{ return model; }}
    }}

""" + indent("\n\n".join(records), "    ") + "\n}"


def traffic_profile(schema):
    *presets, custom = schema["oneOf"]
    assert list(custom["properties"]) == ["custom"]
    setting = java_type(custom["properties"]["custom"])
    enum = enumeration("Preset", {"oneOf": presets}, "TrafficProfile, WireValue")
    constants = "\n".join(f"    Preset {constant(v)} = Preset.{constant(v)};" for p in presets for v in literals(p))
    return f"""public sealed interface TrafficProfile {{
{constants}

{indent(enum, "    ")}

    record Custom({setting} custom) implements TrafficProfile {{
        public Custom {{ java.util.Objects.requireNonNull(custom); }}
    }}
}}"""


OUTPUT.mkdir(parents=True, exist_ok=True)
actions = sorted({action for version in CONTRACT["ocpp"] for action in version["actions"]})
enums = {
    "OcppAction": actions,
    "OcppMeasurand": CONTRACT["ocpp_measurands"],
    "OcpiModule": [path for path, role in CONTRACT["ocpi"]["endpoints"]],
    "OcpiCommand": CONTRACT["ocpi"]["commands"],
    "OpenAdrPath": CONTRACT["openadr"]["paths"],
    "OpenAdrQuery": CONTRACT["openadr"]["query"],
}
for name, values in enums.items():
    emit(name, enumeration(name, {"enum": values}))
for name, fields in [("OcpiStatus", CONTRACT["ocpi"]["status"]), ("OcppMessageType", CONTRACT["ocpp_message_type"])]:
    emit(name, f"public final class {name} {{\n    private {name}() {{}}\n\n" +
         "\n".join(f"    public static final int {field} = {number};" for field, number in fields.items()) + "\n}")
emit("Contract", """public final class Contract {
    private Contract() {}

""" + "\n".join(f"    public static final int {name} = {CONTRACT[key]};"
                for name, key in [("INTERFACE_VERSION", "interface"), ("TICK_HZ", "tick_hz"),
                                  ("MAX_REQUESTS", "max_requests"), ("RESTART_TICKS", "restart_ticks"),
                                  ("EVENT_HISTORY", "event_history"), ("OCPP_MAX_PROFILES", "ocpp_max_profiles"),
                                  ("OCPP_MAX_STACK_LEVEL", "ocpp_max_stack_level")]) + f"""
    public static final String OCPI_VERSION = "{CONTRACT['ocpi']['version']}";
    public static final String OPEN_ADR_VERSION = "{CONTRACT['openadr']['version']}";
    public static final int OPEN_ADR_PAGE_SIZE = {CONTRACT['openadr']['page']};""" + """

    /** Check the loaded contract even if Java inlined constants into an older caller. */
    public static boolean supports(int revision, int hz) {
        return revision == INTERFACE_VERSION && hz == TICK_HZ;
    }
}""")
emit("Pad", "public record Pad(int x, int y) {}")
emit("Connector", "public record Connector(ConnectorId id, ConnectorStandard standard) {}")
generated = {"Contract", "Pad", "Connector", "OcpiStatus", "OcppMessageType", *enums}
while PENDING:
    name = PENDING.pop()
    if name in generated:
        continue
    generated.add(name)
    schema = DEFINITIONS[name]
    if name in ("Operation", "Transition"):
        source = union(name, schema)
    elif name == "TrafficProfile":
        source = traffic_profile(schema)
    elif "properties" in schema:
        source = record(name, schema)
    elif name.endswith("Refusal"):
        source = enumeration(name, schema, "Refusal")
    else:
        source = enumeration(name, schema)
    emit(name, source)
unlisted = SKIPPED | INLINED
missing = DEFINITIONS.keys() - generated - NESTED - unlisted
stale = unlisted & (generated | NESTED) | unlisted - DEFINITIONS.keys()
if missing or stale:
    sys.exit(f"embedding.schema.json changed. No Java type or SKIPPED entry for {sorted(missing)}. "
             f"No longer skipped: {sorted(stale)}.")
for path in OUTPUT.glob("*.java"):
    if path.stem not in generated and path.read_text(encoding="utf-8").startswith(HEADER):
        path.unlink()
