import test from "node:test";
import assert from "node:assert/strict";
import { count } from "../src/cart.js";

test("counts every piece", () => {
  assert.equal(count([{ price: 250, quantity: 2 }]), 2);
});
