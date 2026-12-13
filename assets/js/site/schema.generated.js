// Generated from the v1 schemas by npm run contract. Edit the schemas, then regenerate.
// \0rolldown/runtime.js
var e = (e, t) => () => (t || (e((t = { exports: {} }).exports, t, t.exports), e = null), t.exports), t = /* @__PURE__ */ e(((e, t) => {
	t.exports = function e(t, n) {
		if (t === n) return !0;
		if (t && n && typeof t == "object" && typeof n == "object") {
			if (t.constructor !== n.constructor) return !1;
			var r, i, a;
			if (Array.isArray(t)) {
				if (r = t.length, r != n.length) return !1;
				for (i = r; i-- !== 0;) if (!e(t[i], n[i])) return !1;
				return !0;
			}
			if (t.constructor === RegExp) return t.source === n.source && t.flags === n.flags;
			if (t.valueOf !== Object.prototype.valueOf) return t.valueOf() === n.valueOf();
			if (t.toString !== Object.prototype.toString) return t.toString() === n.toString();
			if (a = Object.keys(t), r = a.length, r !== Object.keys(n).length) return !1;
			for (i = r; i-- !== 0;) if (!Object.prototype.hasOwnProperty.call(n, a[i])) return !1;
			for (i = r; i-- !== 0;) {
				var o = a[i];
				if (!e(t[o], n[o])) return !1;
			}
			return !0;
		}
		return t !== t && n !== n;
	};
})), n = /* @__PURE__ */ e(((e) => {
	Object.defineProperty(e, "__esModule", { value: !0 });
	var n = t();
	n.code = "require(\"ajv/dist/runtime/equal\").default", e.default = n;
})), r = j, i = {
	type: "object",
	required: ["location"],
	additionalProperties: !1,
	properties: {
		contract_version: { const: 1 },
		location: { $ref: "#/definitions/Location" },
		sessions: {
			type: "array",
			items: { $ref: "#/definitions/Session" }
		},
		faults: {
			description: "One current fault per EVSE UID. Omit connector_id for station-wide faults.",
			type: "object",
			propertyNames: { $ref: "#/definitions/Id" },
			additionalProperties: { $ref: "#/definitions/Fault" }
		},
		limits_kw: {
			description: "Cabinet ceiling in kW by EVSE UID. A zero ceiling inhibits delivery.",
			type: "object",
			propertyNames: { $ref: "#/definitions/Id" },
			additionalProperties: {
				type: "number",
				minimum: 0
			}
		},
		measurements: {
			description: "One normalized reading per session ID. Omit when unknown. Do not also send a meter for that session.",
			type: "object",
			propertyNames: { $ref: "#/definitions/Id" },
			additionalProperties: { $ref: "#/definitions/Measurement" }
		},
		meters: {
			description: "One correlated OCPP 2.0.1 MeterValue per session ID.",
			type: "object",
			propertyNames: { $ref: "#/definitions/Id" },
			additionalProperties: { $ref: "#/definitions/MeterValue" }
		},
		vehicles: {
			description: "Visual and battery hints by session ID.",
			type: "object",
			propertyNames: { $ref: "#/definitions/Id" },
			additionalProperties: { anyOf: [{ $ref: "#/definitions/Vehicle" }, { $ref: "#/definitions/VehicleHint" }] }
		},
		traffic: {
			enum: [
				"off",
				"low",
				"medium",
				"high"
			],
			default: "low"
		},
		hero: {
			enum: [
				"Mallard",
				"Ant",
				"Raccoon"
			],
			default: "Mallard"
		},
		layout: { $ref: "#/definitions/Layout" },
		pads: {
			type: "array",
			uniqueItems: !0,
			items: { $ref: "#/definitions/Pad" }
		},
		transformer_kva: {
			type: "number",
			exclusiveMinimum: 0,
			description: "Optional transformer size in kVA."
		}
	}
}, a = Object.prototype.hasOwnProperty, o = n().default, s = /* @__PURE__ */ RegExp("\\S", "u");
function c(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	if (typeof e == "string") {
		if (!s.test(e)) return c.errors = [{
			instancePath: t,
			schemaPath: "#/pattern",
			keyword: "pattern",
			params: { pattern: "\\S" }
		}], !1;
	} else return c.errors = [{
		instancePath: t,
		schemaPath: "#/type",
		keyword: "type",
		params: { type: "string" }
	}], !1;
	return c.errors = null, !0;
}
var l = /* @__PURE__ */ RegExp("^\\d{4}-\\d\\d-\\d\\d[Tt]\\d\\d:\\d\\d:\\d\\d(?:\\.\\d+)?(?:[Zz]|[+-]\\d\\d:\\d\\d)$", "u");
function u(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	if (typeof e == "string") {
		if (!l.test(e)) return u.errors = [{
			instancePath: t,
			schemaPath: "#/pattern",
			keyword: "pattern",
			params: { pattern: "^\\d{4}-\\d\\d-\\d\\d[Tt]\\d\\d:\\d\\d:\\d\\d(?:\\.\\d+)?(?:[Zz]|[+-]\\d\\d:\\d\\d)$" }
		}], !1;
	} else return u.errors = [{
		instancePath: t,
		schemaPath: "#/type",
		keyword: "type",
		params: { type: "string" }
	}], !1;
	return u.errors = null, !0;
}
var d = { enum: [
	"AVAILABLE",
	"CHARGING",
	"OCCUPIED",
	"FINISHED",
	"SUSPENDED",
	"OUTOFORDER",
	"OUT_OF_ORDER",
	"FAULTED",
	"UNAVAILABLE",
	"INOPERATIVE",
	"BLOCKED",
	"RESERVED",
	"PLANNED",
	"UNKNOWN",
	"REMOVED"
] };
function f(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	return e !== "AVAILABLE" && e !== "CHARGING" && e !== "OCCUPIED" && e !== "FINISHED" && e !== "SUSPENDED" && e !== "OUTOFORDER" && e !== "OUT_OF_ORDER" && e !== "FAULTED" && e !== "UNAVAILABLE" && e !== "INOPERATIVE" && e !== "BLOCKED" && e !== "RESERVED" && e !== "PLANNED" && e !== "UNKNOWN" && e !== "REMOVED" ? (f.errors = [{
		instancePath: t,
		schemaPath: "#/enum",
		keyword: "enum",
		params: { allowedValues: d.enum }
	}], !1) : (f.errors = null, !0);
}
function p(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	let a = null, o = 0;
	if (o === 0) {
		if (e && typeof e == "object" && !Array.isArray(e)) {
			let n;
			if (e.id === void 0 && (n = "id") || e.standard === void 0 && (n = "standard") || e.max_electric_power === void 0 && (n = "max_electric_power")) return p.errors = [{
				instancePath: t,
				schemaPath: "#/required",
				keyword: "required",
				params: { missingProperty: n }
			}], !1;
			if (e.id !== void 0) {
				let n = o;
				c(e.id, {
					instancePath: t + "/id",
					parentData: e,
					parentDataProperty: "id",
					rootData: i
				}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
				var s = n === o;
			} else var s = !0;
			if (s) {
				if (e.standard !== void 0) {
					let n = o;
					c(e.standard, {
						instancePath: t + "/standard",
						parentData: e,
						parentDataProperty: "standard",
						rootData: i
					}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
					var s = n === o;
				} else var s = !0;
				if (s) {
					if (e.power_type !== void 0) {
						let n = o;
						c(e.power_type, {
							instancePath: t + "/power_type",
							parentData: e,
							parentDataProperty: "power_type",
							rootData: i
						}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
						var s = n === o;
					} else var s = !0;
					if (s) {
						if (e.max_electric_power !== void 0) {
							let n = e.max_electric_power, r = o;
							if (o === r) {
								if (typeof n == "number" && isFinite(n)) {
									if (n <= 0 || isNaN(n)) return p.errors = [{
										instancePath: t + "/max_electric_power",
										schemaPath: "#/properties/max_electric_power/exclusiveMinimum",
										keyword: "exclusiveMinimum",
										params: {
											comparison: ">",
											limit: 0
										}
									}], !1;
								} else return p.errors = [{
									instancePath: t + "/max_electric_power",
									schemaPath: "#/properties/max_electric_power/type",
									keyword: "type",
									params: { type: "number" }
								}], !1;
							}
							var s = r === o;
						} else var s = !0;
					}
				}
			}
		} else return p.errors = [{
			instancePath: t,
			schemaPath: "#/type",
			keyword: "type",
			params: { type: "object" }
		}], !1;
	}
	return p.errors = a, o === 0;
}
function m(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	let a = null, o = 0, s = o, l = !0, d = o;
	if (e && typeof e == "object" && !Array.isArray(e) && e.status !== void 0 && e.status !== "REMOVED") {
		let e = {};
		a === null ? a = [e] : a.push(e), o++;
	}
	var h = d === o;
	if (o = s, a !== null && (s ? a.length = s : a = null), !h) {
		let n = o;
		if (e && typeof e == "object" && !Array.isArray(e)) {
			let n;
			if (e.connectors === void 0 && (n = "connectors")) return m.errors = [{
				instancePath: t,
				schemaPath: "#/else/required",
				keyword: "required",
				params: { missingProperty: n }
			}], !1;
			if (e.connectors !== void 0) {
				let n = e.connectors;
				if (o === o) {
					if (Array.isArray(n)) {
						if (n.length < 1) return m.errors = [{
							instancePath: t + "/connectors",
							schemaPath: "#/else/properties/connectors/minItems",
							keyword: "minItems",
							params: { limit: 1 }
						}], !1;
					} else return m.errors = [{
						instancePath: t + "/connectors",
						schemaPath: "#/else/properties/connectors/type",
						keyword: "type",
						params: { type: "array" }
					}], !1;
				}
			}
		}
		var h = n === o;
		l = h;
	}
	if (!l) {
		let e = {
			instancePath: t,
			schemaPath: "#/if",
			keyword: "if",
			params: { failingKeyword: "else" }
		};
		return a === null ? a = [e] : a.push(e), o++, m.errors = a, !1;
	}
	if (o === 0) {
		if (e && typeof e == "object" && !Array.isArray(e)) {
			let n;
			if (e.uid === void 0 && (n = "uid") || e.status === void 0 && (n = "status")) return m.errors = [{
				instancePath: t,
				schemaPath: "#/required",
				keyword: "required",
				params: { missingProperty: n }
			}], !1;
			if (e.uid !== void 0) {
				let n = o;
				c(e.uid, {
					instancePath: t + "/uid",
					parentData: e,
					parentDataProperty: "uid",
					rootData: i
				}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
				var g = n === o;
			} else var g = !0;
			if (g) {
				if (e.status !== void 0) {
					let n = o;
					f(e.status, {
						instancePath: t + "/status",
						parentData: e,
						parentDataProperty: "status",
						rootData: i
					}) || (a = a === null ? f.errors : a.concat(f.errors), o = a.length);
					var g = n === o;
				} else var g = !0;
				if (g) {
					if (e.last_updated !== void 0) {
						let n = o;
						u(e.last_updated, {
							instancePath: t + "/last_updated",
							parentData: e,
							parentDataProperty: "last_updated",
							rootData: i
						}) || (a = a === null ? u.errors : a.concat(u.errors), o = a.length);
						var g = n === o;
					} else var g = !0;
					if (g) {
						if (e.connectors !== void 0) {
							let n = e.connectors, r = o;
							if (o === r) {
								if (Array.isArray(n)) {
									let e = n.length;
									for (let r = 0; r < e; r++) {
										let e = o;
										if (p(n[r], {
											instancePath: t + "/connectors/" + r,
											parentData: n,
											parentDataProperty: r,
											rootData: i
										}) || (a = a === null ? p.errors : a.concat(p.errors), o = a.length), e !== o) break;
									}
								} else return m.errors = [{
									instancePath: t + "/connectors",
									schemaPath: "#/properties/connectors/type",
									keyword: "type",
									params: { type: "array" }
								}], !1;
							}
							var g = r === o;
						} else var g = !0;
					}
				}
			}
		} else return m.errors = [{
			instancePath: t,
			schemaPath: "#/type",
			keyword: "type",
			params: { type: "object" }
		}], !1;
	}
	return m.errors = a, o === 0;
}
function h(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	let a = null, o = 0;
	if (o === 0) {
		if (e && typeof e == "object" && !Array.isArray(e)) {
			let n;
			if (e.country_code === void 0 && (n = "country_code") || e.party_id === void 0 && (n = "party_id") || e.id === void 0 && (n = "id") || e.evses === void 0 && (n = "evses")) return h.errors = [{
				instancePath: t,
				schemaPath: "#/required",
				keyword: "required",
				params: { missingProperty: n }
			}], !1;
			if (e.country_code !== void 0) {
				let n = o;
				c(e.country_code, {
					instancePath: t + "/country_code",
					parentData: e,
					parentDataProperty: "country_code",
					rootData: i
				}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
				var s = n === o;
			} else var s = !0;
			if (s) {
				if (e.party_id !== void 0) {
					let n = o;
					c(e.party_id, {
						instancePath: t + "/party_id",
						parentData: e,
						parentDataProperty: "party_id",
						rootData: i
					}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
					var s = n === o;
				} else var s = !0;
				if (s) {
					if (e.id !== void 0) {
						let n = o;
						c(e.id, {
							instancePath: t + "/id",
							parentData: e,
							parentDataProperty: "id",
							rootData: i
						}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
						var s = n === o;
					} else var s = !0;
					if (s) {
						if (e.name !== void 0) {
							let n = o;
							c(e.name, {
								instancePath: t + "/name",
								parentData: e,
								parentDataProperty: "name",
								rootData: i
							}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
							var s = n === o;
						} else var s = !0;
						if (s) {
							if (e.parking_type !== void 0) {
								let n = o;
								if (typeof e.parking_type != "string") return h.errors = [{
									instancePath: t + "/parking_type",
									schemaPath: "#/properties/parking_type/type",
									keyword: "type",
									params: { type: "string" }
								}], !1;
								var s = n === o;
							} else var s = !0;
							if (s) {
								if (e.publish !== void 0) {
									let n = o;
									if (typeof e.publish != "boolean") return h.errors = [{
										instancePath: t + "/publish",
										schemaPath: "#/properties/publish/type",
										keyword: "type",
										params: { type: "boolean" }
									}], !1;
									var s = n === o;
								} else var s = !0;
								if (s) {
									if (e.last_updated !== void 0) {
										let n = o;
										u(e.last_updated, {
											instancePath: t + "/last_updated",
											parentData: e,
											parentDataProperty: "last_updated",
											rootData: i
										}) || (a = a === null ? u.errors : a.concat(u.errors), o = a.length);
										var s = n === o;
									} else var s = !0;
									if (s) {
										if (e.evses !== void 0) {
											let n = e.evses, r = o;
											if (o === r) {
												if (Array.isArray(n)) {
													let e = n.length;
													for (let r = 0; r < e; r++) {
														let e = o;
														if (m(n[r], {
															instancePath: t + "/evses/" + r,
															parentData: n,
															parentDataProperty: r,
															rootData: i
														}) || (a = a === null ? m.errors : a.concat(m.errors), o = a.length), e !== o) break;
													}
												} else return h.errors = [{
													instancePath: t + "/evses",
													schemaPath: "#/properties/evses/type",
													keyword: "type",
													params: { type: "array" }
												}], !1;
											}
											var s = r === o;
										} else var s = !0;
									}
								}
							}
						}
					}
				}
			}
		} else return h.errors = [{
			instancePath: t,
			schemaPath: "#/type",
			keyword: "type",
			params: { type: "object" }
		}], !1;
	}
	return h.errors = a, o === 0;
}
var g = {
	type: "object",
	required: [
		"id",
		"country_code",
		"party_id",
		"location_id",
		"status",
		"evse_uid"
	],
	properties: {
		id: { $ref: "#/definitions/Id" },
		country_code: { $ref: "#/definitions/Id" },
		party_id: { $ref: "#/definitions/Id" },
		location_id: { $ref: "#/definitions/Id" },
		evse_uid: { $ref: "#/definitions/Id" },
		connector_id: { $ref: "#/definitions/Id" },
		status: { enum: [
			"ACTIVE",
			"COMPLETED",
			"INVALID",
			"PENDING",
			"RESERVATION"
		] },
		start_date_time: { $ref: "#/definitions/Timestamp" },
		last_updated: { $ref: "#/definitions/Timestamp" },
		kwh: {
			type: ["number", "null"],
			minimum: 0,
			description: "Delivered energy in kWh."
		},
		charging_periods: {
			type: "array",
			items: { $ref: "#/definitions/Period" }
		}
	}
};
function _(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	let a = null, o = 0;
	if (o === 0) {
		if (e && typeof e == "object" && !Array.isArray(e)) {
			let n;
			if (e.start_date_time === void 0 && (n = "start_date_time") || e.dimensions === void 0 && (n = "dimensions")) return _.errors = [{
				instancePath: t,
				schemaPath: "#/required",
				keyword: "required",
				params: { missingProperty: n }
			}], !1;
			if (e.start_date_time !== void 0) {
				let n = o;
				u(e.start_date_time, {
					instancePath: t + "/start_date_time",
					parentData: e,
					parentDataProperty: "start_date_time",
					rootData: i
				}) || (a = a === null ? u.errors : a.concat(u.errors), o = a.length);
				var s = n === o;
			} else var s = !0;
			if (s) {
				if (e.dimensions !== void 0) {
					let n = e.dimensions, r = o;
					if (o === r) {
						if (Array.isArray(n)) {
							let e = n.length;
							for (let r = 0; r < e; r++) {
								let e = n[r], i = o, s = o, u = !0, d = o;
								if (e && typeof e == "object" && !Array.isArray(e) && e.type !== void 0 && e.type !== "STATE_OF_CHARGE") {
									let e = {};
									a === null ? a = [e] : a.push(e), o++;
								}
								var c = d === o;
								if (o = s, a !== null && (s ? a.length = s : a = null), c) {
									let n = o;
									if (e && typeof e == "object" && !Array.isArray(e) && e.volume !== void 0) {
										let n = e.volume;
										if (o === o) {
											if (typeof n == "number" && isFinite(n)) {
												if (n > 100 || isNaN(n)) return _.errors = [{
													instancePath: t + "/dimensions/" + r + "/volume",
													schemaPath: "#/properties/dimensions/items/then/properties/volume/maximum",
													keyword: "maximum",
													params: {
														comparison: "<=",
														limit: 100
													}
												}], !1;
												if (n < 0 || isNaN(n)) return _.errors = [{
													instancePath: t + "/dimensions/" + r + "/volume",
													schemaPath: "#/properties/dimensions/items/then/properties/volume/minimum",
													keyword: "minimum",
													params: {
														comparison: ">=",
														limit: 0
													}
												}], !1;
											} else return _.errors = [{
												instancePath: t + "/dimensions/" + r + "/volume",
												schemaPath: "#/properties/dimensions/items/then/properties/volume/type",
												keyword: "type",
												params: { type: "number" }
											}], !1;
										}
									}
									var c = n === o;
									u = c;
								}
								if (!u) {
									let e = {
										instancePath: t + "/dimensions/" + r,
										schemaPath: "#/properties/dimensions/items/if",
										keyword: "if",
										params: { failingKeyword: "then" }
									};
									return a === null ? a = [e] : a.push(e), o++, _.errors = a, !1;
								}
								if (o === i) {
									if (e && typeof e == "object" && !Array.isArray(e)) {
										let n;
										if (e.type === void 0 && (n = "type") || e.volume === void 0 && (n = "volume")) return _.errors = [{
											instancePath: t + "/dimensions/" + r,
											schemaPath: "#/properties/dimensions/items/required",
											keyword: "required",
											params: { missingProperty: n }
										}], !1;
										if (e.type !== void 0) {
											let n = o;
											if (typeof e.type != "string") return _.errors = [{
												instancePath: t + "/dimensions/" + r + "/type",
												schemaPath: "#/properties/dimensions/items/properties/type/type",
												keyword: "type",
												params: { type: "string" }
											}], !1;
											var l = n === o;
										} else var l = !0;
										if (l) {
											if (e.volume !== void 0) {
												let n = e.volume, i = o;
												if (!(typeof n == "number" && isFinite(n))) return _.errors = [{
													instancePath: t + "/dimensions/" + r + "/volume",
													schemaPath: "#/properties/dimensions/items/properties/volume/type",
													keyword: "type",
													params: { type: "number" }
												}], !1;
												var l = i === o;
											} else var l = !0;
										}
									} else return _.errors = [{
										instancePath: t + "/dimensions/" + r,
										schemaPath: "#/properties/dimensions/items/type",
										keyword: "type",
										params: { type: "object" }
									}], !1;
								}
								if (i !== o) break;
							}
						} else return _.errors = [{
							instancePath: t + "/dimensions",
							schemaPath: "#/properties/dimensions/type",
							keyword: "type",
							params: { type: "array" }
						}], !1;
					}
					var s = r === o;
				} else var s = !0;
			}
		} else return _.errors = [{
			instancePath: t,
			schemaPath: "#/type",
			keyword: "type",
			params: { type: "object" }
		}], !1;
	}
	return _.errors = a, o === 0;
}
function v(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	let a = null, o = 0;
	if (o === 0) {
		if (e && typeof e == "object" && !Array.isArray(e)) {
			let n;
			if (e.id === void 0 && (n = "id") || e.country_code === void 0 && (n = "country_code") || e.party_id === void 0 && (n = "party_id") || e.location_id === void 0 && (n = "location_id") || e.status === void 0 && (n = "status") || e.evse_uid === void 0 && (n = "evse_uid")) return v.errors = [{
				instancePath: t,
				schemaPath: "#/required",
				keyword: "required",
				params: { missingProperty: n }
			}], !1;
			if (e.id !== void 0) {
				let n = o;
				c(e.id, {
					instancePath: t + "/id",
					parentData: e,
					parentDataProperty: "id",
					rootData: i
				}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
				var s = n === o;
			} else var s = !0;
			if (s) {
				if (e.country_code !== void 0) {
					let n = o;
					c(e.country_code, {
						instancePath: t + "/country_code",
						parentData: e,
						parentDataProperty: "country_code",
						rootData: i
					}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
					var s = n === o;
				} else var s = !0;
				if (s) {
					if (e.party_id !== void 0) {
						let n = o;
						c(e.party_id, {
							instancePath: t + "/party_id",
							parentData: e,
							parentDataProperty: "party_id",
							rootData: i
						}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
						var s = n === o;
					} else var s = !0;
					if (s) {
						if (e.location_id !== void 0) {
							let n = o;
							c(e.location_id, {
								instancePath: t + "/location_id",
								parentData: e,
								parentDataProperty: "location_id",
								rootData: i
							}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
							var s = n === o;
						} else var s = !0;
						if (s) {
							if (e.evse_uid !== void 0) {
								let n = o;
								c(e.evse_uid, {
									instancePath: t + "/evse_uid",
									parentData: e,
									parentDataProperty: "evse_uid",
									rootData: i
								}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
								var s = n === o;
							} else var s = !0;
							if (s) {
								if (e.connector_id !== void 0) {
									let n = o;
									c(e.connector_id, {
										instancePath: t + "/connector_id",
										parentData: e,
										parentDataProperty: "connector_id",
										rootData: i
									}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
									var s = n === o;
								} else var s = !0;
								if (s) {
									if (e.status !== void 0) {
										let n = e.status, r = o;
										if (n !== "ACTIVE" && n !== "COMPLETED" && n !== "INVALID" && n !== "PENDING" && n !== "RESERVATION") return v.errors = [{
											instancePath: t + "/status",
											schemaPath: "#/properties/status/enum",
											keyword: "enum",
											params: { allowedValues: g.properties.status.enum }
										}], !1;
										var s = r === o;
									} else var s = !0;
									if (s) {
										if (e.start_date_time !== void 0) {
											let n = o;
											u(e.start_date_time, {
												instancePath: t + "/start_date_time",
												parentData: e,
												parentDataProperty: "start_date_time",
												rootData: i
											}) || (a = a === null ? u.errors : a.concat(u.errors), o = a.length);
											var s = n === o;
										} else var s = !0;
										if (s) {
											if (e.last_updated !== void 0) {
												let n = o;
												u(e.last_updated, {
													instancePath: t + "/last_updated",
													parentData: e,
													parentDataProperty: "last_updated",
													rootData: i
												}) || (a = a === null ? u.errors : a.concat(u.errors), o = a.length);
												var s = n === o;
											} else var s = !0;
											if (s) {
												if (e.kwh !== void 0) {
													let n = e.kwh, r = o;
													if (!(typeof n == "number" && isFinite(n)) && n !== null) return v.errors = [{
														instancePath: t + "/kwh",
														schemaPath: "#/properties/kwh/type",
														keyword: "type",
														params: { type: g.properties.kwh.type }
													}], !1;
													if (o === r && typeof n == "number" && isFinite(n) && (n < 0 || isNaN(n))) return v.errors = [{
														instancePath: t + "/kwh",
														schemaPath: "#/properties/kwh/minimum",
														keyword: "minimum",
														params: {
															comparison: ">=",
															limit: 0
														}
													}], !1;
													var s = r === o;
												} else var s = !0;
												if (s) {
													if (e.charging_periods !== void 0) {
														let n = e.charging_periods, r = o;
														if (o === r) {
															if (Array.isArray(n)) {
																let e = n.length;
																for (let r = 0; r < e; r++) {
																	let e = o;
																	if (_(n[r], {
																		instancePath: t + "/charging_periods/" + r,
																		parentData: n,
																		parentDataProperty: r,
																		rootData: i
																	}) || (a = a === null ? _.errors : a.concat(_.errors), o = a.length), e !== o) break;
																}
															} else return v.errors = [{
																instancePath: t + "/charging_periods",
																schemaPath: "#/properties/charging_periods/type",
																keyword: "type",
																params: { type: "array" }
															}], !1;
														}
														var s = r === o;
													} else var s = !0;
												}
											}
										}
									}
								}
							}
						}
					}
				}
			}
		} else return v.errors = [{
			instancePath: t,
			schemaPath: "#/type",
			keyword: "type",
			params: { type: "object" }
		}], !1;
	}
	return v.errors = a, o === 0;
}
var y = { enum: [
	"communication_error",
	"stuck_connector",
	"cable_damage",
	"payment_error",
	"ground_fault",
	"firmware_fault",
	"cable_theft"
] };
function b(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	return e !== "communication_error" && e !== "stuck_connector" && e !== "cable_damage" && e !== "payment_error" && e !== "ground_fault" && e !== "firmware_fault" && e !== "cable_theft" ? (b.errors = [{
		instancePath: t,
		schemaPath: "#/enum",
		keyword: "enum",
		params: { allowedValues: y.enum }
	}], !1) : (b.errors = null, !0);
}
function x(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	let a = null, o = 0;
	if (o === 0) {
		if (e && typeof e == "object" && !Array.isArray(e)) {
			let n;
			if (e.type === void 0 && (n = "type")) return x.errors = [{
				instancePath: t,
				schemaPath: "#/required",
				keyword: "required",
				params: { missingProperty: n }
			}], !1;
			{
				let n = o;
				for (let n in e) if (n !== "type" && n !== "connector_id") return x.errors = [{
					instancePath: t,
					schemaPath: "#/additionalProperties",
					keyword: "additionalProperties",
					params: { additionalProperty: n }
				}], !1;
				if (n === o) {
					if (e.type !== void 0) {
						let n = o;
						b(e.type, {
							instancePath: t + "/type",
							parentData: e,
							parentDataProperty: "type",
							rootData: i
						}) || (a = a === null ? b.errors : a.concat(b.errors), o = a.length);
						var s = n === o;
					} else var s = !0;
					if (s) {
						if (e.connector_id !== void 0) {
							let n = o;
							c(e.connector_id, {
								instancePath: t + "/connector_id",
								parentData: e,
								parentDataProperty: "connector_id",
								rootData: i
							}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
							var s = n === o;
						} else var s = !0;
					}
				}
			}
		} else return x.errors = [{
			instancePath: t,
			schemaPath: "#/type",
			keyword: "type",
			params: { type: "object" }
		}], !1;
	}
	return x.errors = a, o === 0;
}
var S = {
	type: "object",
	required: [
		"power_kw",
		"measured_at",
		"source"
	],
	properties: {
		power_kw: {
			type: "number",
			minimum: 0
		},
		measured_at: { $ref: "#/definitions/Timestamp" },
		source: { enum: [
			"instantaneous",
			"averaged",
			"estimated"
		] }
	}
};
function C(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	let a = null, o = 0;
	if (o === 0) {
		if (e && typeof e == "object" && !Array.isArray(e)) {
			let n;
			if (e.power_kw === void 0 && (n = "power_kw") || e.measured_at === void 0 && (n = "measured_at") || e.source === void 0 && (n = "source")) return C.errors = [{
				instancePath: t,
				schemaPath: "#/required",
				keyword: "required",
				params: { missingProperty: n }
			}], !1;
			if (e.power_kw !== void 0) {
				let n = e.power_kw, r = o;
				if (o === r) {
					if (typeof n == "number" && isFinite(n)) {
						if (n < 0 || isNaN(n)) return C.errors = [{
							instancePath: t + "/power_kw",
							schemaPath: "#/properties/power_kw/minimum",
							keyword: "minimum",
							params: {
								comparison: ">=",
								limit: 0
							}
						}], !1;
					} else return C.errors = [{
						instancePath: t + "/power_kw",
						schemaPath: "#/properties/power_kw/type",
						keyword: "type",
						params: { type: "number" }
					}], !1;
				}
				var s = r === o;
			} else var s = !0;
			if (s) {
				if (e.measured_at !== void 0) {
					let n = o;
					u(e.measured_at, {
						instancePath: t + "/measured_at",
						parentData: e,
						parentDataProperty: "measured_at",
						rootData: i
					}) || (a = a === null ? u.errors : a.concat(u.errors), o = a.length);
					var s = n === o;
				} else var s = !0;
				if (s) {
					if (e.source !== void 0) {
						let n = e.source, r = o;
						if (n !== "instantaneous" && n !== "averaged" && n !== "estimated") return C.errors = [{
							instancePath: t + "/source",
							schemaPath: "#/properties/source/enum",
							keyword: "enum",
							params: { allowedValues: S.properties.source.enum }
						}], !1;
						var s = r === o;
					} else var s = !0;
				}
			}
		} else return C.errors = [{
			instancePath: t,
			schemaPath: "#/type",
			keyword: "type",
			params: { type: "object" }
		}], !1;
	}
	return C.errors = a, o === 0;
}
function w(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	let a = null, o = 0;
	if (o === 0) {
		if (e && typeof e == "object" && !Array.isArray(e)) {
			let n;
			if (e.timestamp === void 0 && (n = "timestamp") || e.sampledValue === void 0 && (n = "sampledValue")) return w.errors = [{
				instancePath: t,
				schemaPath: "#/required",
				keyword: "required",
				params: { missingProperty: n }
			}], !1;
			if (e.timestamp !== void 0) {
				let n = o;
				u(e.timestamp, {
					instancePath: t + "/timestamp",
					parentData: e,
					parentDataProperty: "timestamp",
					rootData: i
				}) || (a = a === null ? u.errors : a.concat(u.errors), o = a.length);
				var s = n === o;
			} else var s = !0;
			if (s) {
				if (e.sampledValue !== void 0) {
					let n = e.sampledValue, r = o;
					if (o === r) {
						if (Array.isArray(n)) {
							let e = n.length;
							for (let r = 0; r < e; r++) {
								let e = n[r], i = o;
								if (o === i) {
									if (e && typeof e == "object" && !Array.isArray(e)) {
										let n;
										if (e.value === void 0 && (n = "value")) return w.errors = [{
											instancePath: t + "/sampledValue/" + r,
											schemaPath: "#/properties/sampledValue/items/required",
											keyword: "required",
											params: { missingProperty: n }
										}], !1;
										if (e.value !== void 0) {
											let n = e.value, i = o;
											if (!(typeof n == "number" && isFinite(n))) return w.errors = [{
												instancePath: t + "/sampledValue/" + r + "/value",
												schemaPath: "#/properties/sampledValue/items/properties/value/type",
												keyword: "type",
												params: { type: "number" }
											}], !1;
											var c = i === o;
										} else var c = !0;
										if (c) {
											if (e.measurand !== void 0) {
												let n = o;
												if (typeof e.measurand != "string") return w.errors = [{
													instancePath: t + "/sampledValue/" + r + "/measurand",
													schemaPath: "#/properties/sampledValue/items/properties/measurand/type",
													keyword: "type",
													params: { type: "string" }
												}], !1;
												var c = n === o;
											} else var c = !0;
											if (c) {
												if (e.location !== void 0) {
													let n = o;
													if (typeof e.location != "string") return w.errors = [{
														instancePath: t + "/sampledValue/" + r + "/location",
														schemaPath: "#/properties/sampledValue/items/properties/location/type",
														keyword: "type",
														params: { type: "string" }
													}], !1;
													var c = n === o;
												} else var c = !0;
												if (c) {
													if (e.phase !== void 0) {
														let n = o;
														if (typeof e.phase != "string") return w.errors = [{
															instancePath: t + "/sampledValue/" + r + "/phase",
															schemaPath: "#/properties/sampledValue/items/properties/phase/type",
															keyword: "type",
															params: { type: "string" }
														}], !1;
														var c = n === o;
													} else var c = !0;
													if (c) {
														if (e.unitOfMeasure !== void 0) {
															let n = e.unitOfMeasure, i = o;
															if (o === i) {
																if (n && typeof n == "object" && !Array.isArray(n)) {
																	if (n.unit !== void 0) {
																		let e = o;
																		if (typeof n.unit != "string") return w.errors = [{
																			instancePath: t + "/sampledValue/" + r + "/unitOfMeasure/unit",
																			schemaPath: "#/properties/sampledValue/items/properties/unitOfMeasure/properties/unit/type",
																			keyword: "type",
																			params: { type: "string" }
																		}], !1;
																		var l = e === o;
																	} else var l = !0;
																	if (l) {
																		if (n.multiplier !== void 0) {
																			let e = n.multiplier, i = o;
																			if (typeof e != "number" || e % 1 || isNaN(e) || !isFinite(e)) return w.errors = [{
																				instancePath: t + "/sampledValue/" + r + "/unitOfMeasure/multiplier",
																				schemaPath: "#/properties/sampledValue/items/properties/unitOfMeasure/properties/multiplier/type",
																				keyword: "type",
																				params: { type: "integer" }
																			}], !1;
																			var l = i === o;
																		} else var l = !0;
																	}
																} else return w.errors = [{
																	instancePath: t + "/sampledValue/" + r + "/unitOfMeasure",
																	schemaPath: "#/properties/sampledValue/items/properties/unitOfMeasure/type",
																	keyword: "type",
																	params: { type: "object" }
																}], !1;
															}
															var c = i === o;
														} else var c = !0;
													}
												}
											}
										}
									} else return w.errors = [{
										instancePath: t + "/sampledValue/" + r,
										schemaPath: "#/properties/sampledValue/items/type",
										keyword: "type",
										params: { type: "object" }
									}], !1;
								}
								if (i !== o) break;
							}
						} else return w.errors = [{
							instancePath: t + "/sampledValue",
							schemaPath: "#/properties/sampledValue/type",
							keyword: "type",
							params: { type: "array" }
						}], !1;
					}
					var s = r === o;
				} else var s = !0;
			}
		} else return w.errors = [{
			instancePath: t,
			schemaPath: "#/type",
			keyword: "type",
			params: { type: "object" }
		}], !1;
	}
	return w.errors = a, o === 0;
}
function T(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	if (typeof e == "string") {
		if (!s.test(e)) return T.errors = [{
			instancePath: t,
			schemaPath: "#/pattern",
			keyword: "pattern",
			params: { pattern: "\\S" }
		}], !1;
	} else return T.errors = [{
		instancePath: t,
		schemaPath: "#/type",
		keyword: "type",
		params: { type: "string" }
	}], !1;
	return T.errors = null, !0;
}
var E = {
	type: "object",
	properties: {
		type: { anyOf: [{ $ref: "#/definitions/Vehicle" }, { type: "null" }] },
		capacity_kwh: {
			type: ["number", "null"],
			exclusiveMinimum: 0
		},
		target_soc: {
			type: ["number", "null"],
			minimum: 0,
			maximum: 100,
			description: "Percent."
		}
	}
};
function D(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	let a = null, o = 0;
	if (o === 0) {
		if (e && typeof e == "object" && !Array.isArray(e)) {
			if (e.type !== void 0) {
				let n = e.type, r = o, l = o, u = !1, d = o;
				T(n, {
					instancePath: t + "/type",
					parentData: e,
					parentDataProperty: "type",
					rootData: i
				}) || (a = a === null ? T.errors : a.concat(T.errors), o = a.length);
				var s = d === o;
				if (u ||= s, !u) {
					let e = o;
					if (n !== null) {
						let e = {
							instancePath: t + "/type",
							schemaPath: "#/properties/type/anyOf/1/type",
							keyword: "type",
							params: { type: "null" }
						};
						a === null ? a = [e] : a.push(e), o++;
					}
					var s = e === o;
					u ||= s;
				}
				if (u) o = l, a !== null && (l ? a.length = l : a = null);
				else {
					let e = {
						instancePath: t + "/type",
						schemaPath: "#/properties/type/anyOf",
						keyword: "anyOf",
						params: {}
					};
					return a === null ? a = [e] : a.push(e), o++, D.errors = a, !1;
				}
				var c = r === o;
			} else var c = !0;
			if (c) {
				if (e.capacity_kwh !== void 0) {
					let n = e.capacity_kwh, r = o;
					if (!(typeof n == "number" && isFinite(n)) && n !== null) return D.errors = [{
						instancePath: t + "/capacity_kwh",
						schemaPath: "#/properties/capacity_kwh/type",
						keyword: "type",
						params: { type: E.properties.capacity_kwh.type }
					}], !1;
					if (o === r && typeof n == "number" && isFinite(n) && (n <= 0 || isNaN(n))) return D.errors = [{
						instancePath: t + "/capacity_kwh",
						schemaPath: "#/properties/capacity_kwh/exclusiveMinimum",
						keyword: "exclusiveMinimum",
						params: {
							comparison: ">",
							limit: 0
						}
					}], !1;
					var c = r === o;
				} else var c = !0;
				if (c) {
					if (e.target_soc !== void 0) {
						let n = e.target_soc, r = o;
						if (!(typeof n == "number" && isFinite(n)) && n !== null) return D.errors = [{
							instancePath: t + "/target_soc",
							schemaPath: "#/properties/target_soc/type",
							keyword: "type",
							params: { type: E.properties.target_soc.type }
						}], !1;
						if (o === r && typeof n == "number" && isFinite(n)) {
							if (n > 100 || isNaN(n)) return D.errors = [{
								instancePath: t + "/target_soc",
								schemaPath: "#/properties/target_soc/maximum",
								keyword: "maximum",
								params: {
									comparison: "<=",
									limit: 100
								}
							}], !1;
							if (n < 0 || isNaN(n)) return D.errors = [{
								instancePath: t + "/target_soc",
								schemaPath: "#/properties/target_soc/minimum",
								keyword: "minimum",
								params: {
									comparison: ">=",
									limit: 0
								}
							}], !1;
						}
						var c = r === o;
					} else var c = !0;
				}
			}
		} else return D.errors = [{
			instancePath: t,
			schemaPath: "#/type",
			keyword: "type",
			params: { type: "object" }
		}], !1;
	}
	return D.errors = a, o === 0;
}
var O = { enum: [
	"first-street",
	"quick-charge",
	"fleet-depot",
	"curbside",
	"scooter-alley",
	"marina",
	"dirtworks",
	"frostpeak"
] };
function k(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	return e !== "first-street" && e !== "quick-charge" && e !== "fleet-depot" && e !== "curbside" && e !== "scooter-alley" && e !== "marina" && e !== "dirtworks" && e !== "frostpeak" ? (k.errors = [{
		instancePath: t,
		schemaPath: "#/enum",
		keyword: "enum",
		params: { allowedValues: O.enum }
	}], !1) : (k.errors = null, !0);
}
function A(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	if (Array.isArray(e)) {
		if (e.length > 2) return A.errors = [{
			instancePath: t,
			schemaPath: "#/maxItems",
			keyword: "maxItems",
			params: { limit: 2 }
		}], !1;
		if (e.length < 2) return A.errors = [{
			instancePath: t,
			schemaPath: "#/minItems",
			keyword: "minItems",
			params: { limit: 2 }
		}], !1;
		{
			let n = e.length;
			for (let r = 0; r < n; r++) {
				let n = e[r];
				if (typeof n != "number" || n % 1 || isNaN(n) || !isFinite(n)) return A.errors = [{
					instancePath: t + "/" + r,
					schemaPath: "#/items/type",
					keyword: "type",
					params: { type: "integer" }
				}], !1;
				if (typeof n == "number" && isFinite(n)) {
					if (n > 0x7fffffff || isNaN(n)) return A.errors = [{
						instancePath: t + "/" + r,
						schemaPath: "#/items/maximum",
						keyword: "maximum",
						params: {
							comparison: "<=",
							limit: 0x7fffffff
						}
					}], !1;
					if (n < 0 || isNaN(n)) return A.errors = [{
						instancePath: t + "/" + r,
						schemaPath: "#/items/minimum",
						keyword: "minimum",
						params: {
							comparison: ">=",
							limit: 0
						}
					}], !1;
				}
			}
		}
	} else return A.errors = [{
		instancePath: t,
		schemaPath: "#/type",
		keyword: "type",
		params: { type: "array" }
	}], !1;
	return A.errors = null, !0;
}
function j(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: s = e } = {}) {
	let l = null, u = 0;
	if (u === 0) {
		if (e && typeof e == "object" && !Array.isArray(e)) {
			let n;
			if (e.location === void 0 && (n = "location")) return j.errors = [{
				instancePath: t,
				schemaPath: "#/required",
				keyword: "required",
				params: { missingProperty: n }
			}], !1;
			{
				let n = u;
				for (let n in e) if (!a.call(i.properties, n)) return j.errors = [{
					instancePath: t,
					schemaPath: "#/additionalProperties",
					keyword: "additionalProperties",
					params: { additionalProperty: n }
				}], !1;
				if (n === u) {
					if (e.contract_version !== void 0) {
						let n = u;
						if (e.contract_version !== 1) return j.errors = [{
							instancePath: t + "/contract_version",
							schemaPath: "#/properties/contract_version/const",
							keyword: "const",
							params: { allowedValue: 1 }
						}], !1;
						var d = n === u;
					} else var d = !0;
					if (d) {
						if (e.location !== void 0) {
							let n = u;
							h(e.location, {
								instancePath: t + "/location",
								parentData: e,
								parentDataProperty: "location",
								rootData: s
							}) || (l = l === null ? h.errors : l.concat(h.errors), u = l.length);
							var d = n === u;
						} else var d = !0;
						if (d) {
							if (e.sessions !== void 0) {
								let n = e.sessions, r = u;
								if (u === r) {
									if (Array.isArray(n)) {
										let e = n.length;
										for (let r = 0; r < e; r++) {
											let e = u;
											if (v(n[r], {
												instancePath: t + "/sessions/" + r,
												parentData: n,
												parentDataProperty: r,
												rootData: s
											}) || (l = l === null ? v.errors : l.concat(v.errors), u = l.length), e !== u) break;
										}
									} else return j.errors = [{
										instancePath: t + "/sessions",
										schemaPath: "#/properties/sessions/type",
										keyword: "type",
										params: { type: "array" }
									}], !1;
								}
								var d = r === u;
							} else var d = !0;
							if (d) {
								if (e.faults !== void 0) {
									let n = e.faults, r = u;
									if (u === r) {
										if (n && typeof n == "object" && !Array.isArray(n)) {
											for (let e in n) {
												let r = u;
												c(e, {
													instancePath: t + "/faults",
													parentData: n,
													parentDataProperty: "faults",
													rootData: s
												}) || (l = l === null ? c.errors : l.concat(c.errors), u = l.length);
												var f = r === u;
												if (!f) {
													let n = {
														instancePath: t + "/faults",
														schemaPath: "#/properties/faults/propertyNames",
														keyword: "propertyNames",
														params: { propertyName: e }
													};
													return l === null ? l = [n] : l.push(n), u++, j.errors = l, !1;
												}
											}
											if (f) for (let e in n) {
												let r = u;
												if (x(n[e], {
													instancePath: t + "/faults/" + e.replace(/~/g, "~0").replace(/\//g, "~1"),
													parentData: n,
													parentDataProperty: e,
													rootData: s
												}) || (l = l === null ? x.errors : l.concat(x.errors), u = l.length), r !== u) break;
											}
										} else return j.errors = [{
											instancePath: t + "/faults",
											schemaPath: "#/properties/faults/type",
											keyword: "type",
											params: { type: "object" }
										}], !1;
									}
									var d = r === u;
								} else var d = !0;
								if (d) {
									if (e.limits_kw !== void 0) {
										let n = e.limits_kw, r = u;
										if (u === r) {
											if (n && typeof n == "object" && !Array.isArray(n)) {
												for (let e in n) {
													let r = u;
													c(e, {
														instancePath: t + "/limits_kw",
														parentData: n,
														parentDataProperty: "limits_kw",
														rootData: s
													}) || (l = l === null ? c.errors : l.concat(c.errors), u = l.length);
													var p = r === u;
													if (!p) {
														let n = {
															instancePath: t + "/limits_kw",
															schemaPath: "#/properties/limits_kw/propertyNames",
															keyword: "propertyNames",
															params: { propertyName: e }
														};
														return l === null ? l = [n] : l.push(n), u++, j.errors = l, !1;
													}
												}
												if (p) for (let e in n) {
													let r = n[e], i = u;
													if (u === i) {
														if (typeof r == "number" && isFinite(r)) {
															if (r < 0 || isNaN(r)) return j.errors = [{
																instancePath: t + "/limits_kw/" + e.replace(/~/g, "~0").replace(/\//g, "~1"),
																schemaPath: "#/properties/limits_kw/additionalProperties/minimum",
																keyword: "minimum",
																params: {
																	comparison: ">=",
																	limit: 0
																}
															}], !1;
														} else return j.errors = [{
															instancePath: t + "/limits_kw/" + e.replace(/~/g, "~0").replace(/\//g, "~1"),
															schemaPath: "#/properties/limits_kw/additionalProperties/type",
															keyword: "type",
															params: { type: "number" }
														}], !1;
													}
													if (i !== u) break;
												}
											} else return j.errors = [{
												instancePath: t + "/limits_kw",
												schemaPath: "#/properties/limits_kw/type",
												keyword: "type",
												params: { type: "object" }
											}], !1;
										}
										var d = r === u;
									} else var d = !0;
									if (d) {
										if (e.measurements !== void 0) {
											let n = e.measurements, r = u;
											if (u === r) {
												if (n && typeof n == "object" && !Array.isArray(n)) {
													for (let e in n) {
														let r = u;
														c(e, {
															instancePath: t + "/measurements",
															parentData: n,
															parentDataProperty: "measurements",
															rootData: s
														}) || (l = l === null ? c.errors : l.concat(c.errors), u = l.length);
														var m = r === u;
														if (!m) {
															let n = {
																instancePath: t + "/measurements",
																schemaPath: "#/properties/measurements/propertyNames",
																keyword: "propertyNames",
																params: { propertyName: e }
															};
															return l === null ? l = [n] : l.push(n), u++, j.errors = l, !1;
														}
													}
													if (m) for (let e in n) {
														let r = u;
														if (C(n[e], {
															instancePath: t + "/measurements/" + e.replace(/~/g, "~0").replace(/\//g, "~1"),
															parentData: n,
															parentDataProperty: e,
															rootData: s
														}) || (l = l === null ? C.errors : l.concat(C.errors), u = l.length), r !== u) break;
													}
												} else return j.errors = [{
													instancePath: t + "/measurements",
													schemaPath: "#/properties/measurements/type",
													keyword: "type",
													params: { type: "object" }
												}], !1;
											}
											var d = r === u;
										} else var d = !0;
										if (d) {
											if (e.meters !== void 0) {
												let n = e.meters, r = u;
												if (u === r) {
													if (n && typeof n == "object" && !Array.isArray(n)) {
														for (let e in n) {
															let r = u;
															c(e, {
																instancePath: t + "/meters",
																parentData: n,
																parentDataProperty: "meters",
																rootData: s
															}) || (l = l === null ? c.errors : l.concat(c.errors), u = l.length);
															var g = r === u;
															if (!g) {
																let n = {
																	instancePath: t + "/meters",
																	schemaPath: "#/properties/meters/propertyNames",
																	keyword: "propertyNames",
																	params: { propertyName: e }
																};
																return l === null ? l = [n] : l.push(n), u++, j.errors = l, !1;
															}
														}
														if (g) for (let e in n) {
															let r = u;
															if (w(n[e], {
																instancePath: t + "/meters/" + e.replace(/~/g, "~0").replace(/\//g, "~1"),
																parentData: n,
																parentDataProperty: e,
																rootData: s
															}) || (l = l === null ? w.errors : l.concat(w.errors), u = l.length), r !== u) break;
														}
													} else return j.errors = [{
														instancePath: t + "/meters",
														schemaPath: "#/properties/meters/type",
														keyword: "type",
														params: { type: "object" }
													}], !1;
												}
												var d = r === u;
											} else var d = !0;
											if (d) {
												if (e.vehicles !== void 0) {
													let n = e.vehicles, r = u;
													if (u === r) {
														if (n && typeof n == "object" && !Array.isArray(n)) {
															for (let e in n) {
																let r = u;
																c(e, {
																	instancePath: t + "/vehicles",
																	parentData: n,
																	parentDataProperty: "vehicles",
																	rootData: s
																}) || (l = l === null ? c.errors : l.concat(c.errors), u = l.length);
																var _ = r === u;
																if (!_) {
																	let n = {
																		instancePath: t + "/vehicles",
																		schemaPath: "#/properties/vehicles/propertyNames",
																		keyword: "propertyNames",
																		params: { propertyName: e }
																	};
																	return l === null ? l = [n] : l.push(n), u++, j.errors = l, !1;
																}
															}
															if (_) for (let e in n) {
																let r = n[e], i = u, a = u, o = !1, c = u;
																T(r, {
																	instancePath: t + "/vehicles/" + e.replace(/~/g, "~0").replace(/\//g, "~1"),
																	parentData: n,
																	parentDataProperty: e,
																	rootData: s
																}) || (l = l === null ? T.errors : l.concat(T.errors), u = l.length);
																var y = c === u;
																if (o ||= y, !o) {
																	let i = u;
																	D(r, {
																		instancePath: t + "/vehicles/" + e.replace(/~/g, "~0").replace(/\//g, "~1"),
																		parentData: n,
																		parentDataProperty: e,
																		rootData: s
																	}) || (l = l === null ? D.errors : l.concat(D.errors), u = l.length);
																	var y = i === u;
																	o ||= y;
																}
																if (o) u = a, l !== null && (a ? l.length = a : l = null);
																else {
																	let n = {
																		instancePath: t + "/vehicles/" + e.replace(/~/g, "~0").replace(/\//g, "~1"),
																		schemaPath: "#/properties/vehicles/additionalProperties/anyOf",
																		keyword: "anyOf",
																		params: {}
																	};
																	return l === null ? l = [n] : l.push(n), u++, j.errors = l, !1;
																}
																if (i !== u) break;
															}
														} else return j.errors = [{
															instancePath: t + "/vehicles",
															schemaPath: "#/properties/vehicles/type",
															keyword: "type",
															params: { type: "object" }
														}], !1;
													}
													var d = r === u;
												} else var d = !0;
												if (d) {
													if (e.traffic !== void 0) {
														let n = e.traffic, r = u;
														if (n !== "off" && n !== "low" && n !== "medium" && n !== "high") return j.errors = [{
															instancePath: t + "/traffic",
															schemaPath: "#/properties/traffic/enum",
															keyword: "enum",
															params: { allowedValues: i.properties.traffic.enum }
														}], !1;
														var d = r === u;
													} else var d = !0;
													if (d) {
														if (e.hero !== void 0) {
															let n = e.hero, r = u;
															if (n !== "Mallard" && n !== "Ant" && n !== "Raccoon") return j.errors = [{
																instancePath: t + "/hero",
																schemaPath: "#/properties/hero/enum",
																keyword: "enum",
																params: { allowedValues: i.properties.hero.enum }
															}], !1;
															var d = r === u;
														} else var d = !0;
														if (d) {
															if (e.layout !== void 0) {
																let n = u;
																k(e.layout, {
																	instancePath: t + "/layout",
																	parentData: e,
																	parentDataProperty: "layout",
																	rootData: s
																}) || (l = l === null ? k.errors : l.concat(k.errors), u = l.length);
																var d = n === u;
															} else var d = !0;
															if (d) {
																if (e.pads !== void 0) {
																	let n = e.pads, r = u;
																	if (u === r) {
																		if (Array.isArray(n)) {
																			var b = !0;
																			let e = n.length;
																			for (let r = 0; r < e; r++) {
																				let e = u;
																				A(n[r], {
																					instancePath: t + "/pads/" + r,
																					parentData: n,
																					parentDataProperty: r,
																					rootData: s
																				}) || (l = l === null ? A.errors : l.concat(A.errors), u = l.length);
																				var b = e === u;
																				if (!b) break;
																			}
																			if (b) {
																				let e = n.length, r;
																				if (e > 1) {
																					for (; e--;) for (r = e; r--;) if (o(n[e], n[r])) return j.errors = [{
																						instancePath: t + "/pads",
																						schemaPath: "#/properties/pads/uniqueItems",
																						keyword: "uniqueItems",
																						params: {
																							i: e,
																							j: r
																						}
																					}], !1;
																				}
																			}
																		} else return j.errors = [{
																			instancePath: t + "/pads",
																			schemaPath: "#/properties/pads/type",
																			keyword: "type",
																			params: { type: "array" }
																		}], !1;
																	}
																	var d = r === u;
																} else var d = !0;
																if (d) {
																	if (e.transformer_kva !== void 0) {
																		let n = e.transformer_kva, r = u;
																		if (u === r) {
																			if (typeof n == "number" && isFinite(n)) {
																				if (n <= 0 || isNaN(n)) return j.errors = [{
																					instancePath: t + "/transformer_kva",
																					schemaPath: "#/properties/transformer_kva/exclusiveMinimum",
																					keyword: "exclusiveMinimum",
																					params: {
																						comparison: ">",
																						limit: 0
																					}
																				}], !1;
																			} else return j.errors = [{
																				instancePath: t + "/transformer_kva",
																				schemaPath: "#/properties/transformer_kva/type",
																				keyword: "type",
																				params: { type: "number" }
																			}], !1;
																		}
																		var d = r === u;
																	} else var d = !0;
																}
															}
														}
													}
												}
											}
										}
									}
								}
							}
						}
					}
				}
			}
		} else return j.errors = [{
			instancePath: t,
			schemaPath: "#/type",
			keyword: "type",
			params: { type: "object" }
		}], !1;
	}
	return j.errors = l, u === 0;
}
var M = N;
function N(e, { instancePath: t = "", parentData: n, parentDataProperty: r, rootData: i = e } = {}) {
	let a = null, o = 0;
	if (o === 0) {
		if (e && typeof e == "object" && !Array.isArray(e)) {
			let n;
			if (e.country_code === void 0 && (n = "country_code") || e.party_id === void 0 && (n = "party_id") || e.id === void 0 && (n = "id") || e.evses === void 0 && (n = "evses")) return N.errors = [{
				instancePath: t,
				schemaPath: "#/required",
				keyword: "required",
				params: { missingProperty: n }
			}], !1;
			if (e.country_code !== void 0) {
				let n = o;
				c(e.country_code, {
					instancePath: t + "/country_code",
					parentData: e,
					parentDataProperty: "country_code",
					rootData: i
				}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
				var s = n === o;
			} else var s = !0;
			if (s) {
				if (e.party_id !== void 0) {
					let n = o;
					c(e.party_id, {
						instancePath: t + "/party_id",
						parentData: e,
						parentDataProperty: "party_id",
						rootData: i
					}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
					var s = n === o;
				} else var s = !0;
				if (s) {
					if (e.id !== void 0) {
						let n = o;
						c(e.id, {
							instancePath: t + "/id",
							parentData: e,
							parentDataProperty: "id",
							rootData: i
						}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
						var s = n === o;
					} else var s = !0;
					if (s) {
						if (e.name !== void 0) {
							let n = o;
							c(e.name, {
								instancePath: t + "/name",
								parentData: e,
								parentDataProperty: "name",
								rootData: i
							}) || (a = a === null ? c.errors : a.concat(c.errors), o = a.length);
							var s = n === o;
						} else var s = !0;
						if (s) {
							if (e.parking_type !== void 0) {
								let n = o;
								if (typeof e.parking_type != "string") return N.errors = [{
									instancePath: t + "/parking_type",
									schemaPath: "#/properties/parking_type/type",
									keyword: "type",
									params: { type: "string" }
								}], !1;
								var s = n === o;
							} else var s = !0;
							if (s) {
								if (e.publish !== void 0) {
									let n = o;
									if (typeof e.publish != "boolean") return N.errors = [{
										instancePath: t + "/publish",
										schemaPath: "#/properties/publish/type",
										keyword: "type",
										params: { type: "boolean" }
									}], !1;
									var s = n === o;
								} else var s = !0;
								if (s) {
									if (e.last_updated !== void 0) {
										let n = o;
										u(e.last_updated, {
											instancePath: t + "/last_updated",
											parentData: e,
											parentDataProperty: "last_updated",
											rootData: i
										}) || (a = a === null ? u.errors : a.concat(u.errors), o = a.length);
										var s = n === o;
									} else var s = !0;
									if (s) {
										if (e.evses !== void 0) {
											let n = e.evses, r = o;
											if (o === r) {
												if (Array.isArray(n)) {
													let e = n.length;
													for (let r = 0; r < e; r++) {
														let e = o;
														if (m(n[r], {
															instancePath: t + "/evses/" + r,
															parentData: n,
															parentDataProperty: r,
															rootData: i
														}) || (a = a === null ? m.errors : a.concat(m.errors), o = a.length), e !== o) break;
													}
												} else return N.errors = [{
													instancePath: t + "/evses",
													schemaPath: "#/properties/evses/type",
													keyword: "type",
													params: { type: "array" }
												}], !1;
											}
											var s = r === o;
										} else var s = !0;
									}
								}
							}
						}
					}
				}
			}
		} else return N.errors = [{
			instancePath: t,
			schemaPath: "#/type",
			keyword: "type",
			params: { type: "object" }
		}], !1;
	}
	return N.errors = a, o === 0;
}
export { M as checkLocation, r as checkSite };
