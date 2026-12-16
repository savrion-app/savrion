// What the customer has to pay, in cents.
export function total(items) {
  let sum = 0;
  for (const item of items) {
    sum += item.price;
  }
  return sum;
}

export function count(items) {
  return items.reduce((n, item) => n + item.quantity, 0);
}
