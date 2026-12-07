import { describe, expect, it } from "vitest";
import { fieldError, fieldPayload, todoListQuery, todoPayload, type ClientField } from "./ClientExtras";

const f = (o: Partial<ClientField>): ClientField => ({ id: "1", name: "F", description: "", field_type: "text", options: [], required: false, admin_only: false, sort_order: 0, ...o });

describe("fieldPayload", () => {
  it("splits dropdown options and drops them for other types", () => {
    const base = { name: " Src ", description: "", options: "A\n\n B \n", required: true, admin_only: false, sort_order: 2 };
    expect(fieldPayload({ ...base, field_type: "dropdown" })).toMatchObject({ name: "Src", options: ["A", "B"], required: true, sort_order: 2 });
    expect(fieldPayload({ ...base, field_type: "text" }).options).toEqual([]);
  });
});

describe("fieldError", () => {
  it("enforces required and link format", () => {
    expect(fieldError(f({ required: true }), " ")).toBe("error.field_required");
    expect(fieldError(f({}), "")).toBeNull();
    expect(fieldError(f({ field_type: "checkbox", required: true }), "0")).toBe("error.field_required");
    expect(fieldError(f({ field_type: "link" }), "ftp://x")).toBe("fields.bad_link");
    expect(fieldError(f({ field_type: "link" }), "https://a.b")).toBeNull();
    expect(fieldError(f({ field_type: "dropdown", options: ["A", "B"] }), "C")).toBe("fields.bad_choice");
    expect(fieldError(f({ field_type: "dropdown", options: ["A"], required: true }), "")).toBe("error.field_required");
  });
});

describe("todoPayload", () => {
  it("trims text and normalizes empty links to null", () => {
    expect(todoPayload({ title: " Call back ", description: " note ", due_date: "", customer_id: "c1", ticket_id: "" })).toEqual({
      title: "Call back",
      description: "note",
      status: "pending",
      due_date: null,
      assigned_to: null,
      customer_id: "c1",
      ticket_id: null,
    });
  });
});

describe("todoListQuery", () => {
  it("builds status and link filters", () => {
    expect(todoListQuery()).toBe("");
    expect(todoListQuery({ status: "all" })).toBe("");
    expect(todoListQuery({ status: "open", customerId: "c1" })).toBe("?status=open&customer_id=c1");
    expect(todoListQuery({ ticketId: "t1" })).toBe("?ticket_id=t1");
  });
});
import {
  fieldError,
  fieldPayload,
  fieldRequired,
  fieldVisible,
  isConditional,
  type ClientField,
} from "./ClientExtras";
const f = (o: Partial<ClientField>): ClientField => ({
  id: "1",
  name: "F",
  description: "",
  field_type: "text",
  options: [],
  required: false,
  admin_only: false,
  sort_order: 0,
  show_countries: [],
  show_field_id: null,
  show_field_values: [],
  require_countries: [],
  require_field_id: null,
  require_field_values: [],
  ...o,
    const base = {
      name: " Src ",
      description: "",
      options: "A\n\n B \n",
      required: true,
      admin_only: false,
      sort_order: 2,
      show_countries: "ro, de",
      show_field_id: "",
      show_field_values: "",
      require_countries: "RO",
      require_field_id: "peer",
      require_field_values: "Business\n",
    };
    expect(fieldPayload({ ...base, field_type: "dropdown" })).toMatchObject({
      name: "Src",
      options: ["A", "B"],
      required: true,
      sort_order: 2,
      show_countries: ["RO", "DE"],
      require_countries: ["RO"],
      require_field_id: "peer",
      require_field_values: ["Business"],
    expect(fieldError(f({}), "", true)).toBe("error.field_required");
describe("conditional visibility", () => {
  it("gates show and require by country and peer field", () => {
    const c = f({ show_countries: ["RO", "DE"], require_countries: ["RO"] });
    expect(fieldVisible(c, "US", {})).toBe(false);
    expect(fieldVisible(c, "ro", {})).toBe(true);
    expect(fieldRequired(c, "RO", {})).toBe(true);
    expect(fieldRequired(c, "DE", {})).toBe(false);
    const peer = f({
      id: "vat",
      show_field_id: "type",
      show_field_values: ["Business"],
      require_field_id: "type",
      require_field_values: ["Business"],
    expect(fieldVisible(peer, "US", { type: "Personal" })).toBe(false);
    expect(fieldVisible(peer, "US", { type: "Business" })).toBe(true);
    expect(fieldRequired(peer, "US", { type: "Business" })).toBe(true);
    expect(isConditional(peer)).toBe(true);
    expect(isConditional(f({}))).toBe(false);
