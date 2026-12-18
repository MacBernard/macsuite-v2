// Correction list #7 item 6 (Benedict, Dec 18 2026): menu categories are
// dropdown selections from the standard lists, not free text. The
// restaurant set comes from his own v1 walkthrough (Administrator (2).mp4,
// the Order screen's Categories picker, groups kept exactly as v1 shows
// them, including the v1 spelling "Stater"); the bar set is the V1 bar POS
// demo's tiles (correction list #5, Dec 17 2026).
export const RESTAURANT_CATEGORY_GROUPS: { group: string; options: string[] }[] = [
  { group: "Drinks", options: ["Can Beer", "Energy Drinks", "Gin/Wine", "Soft Drinks", "Water"] },
  { group: "Soft meal", options: ["Beverage", "Bread", "Breakfast", "Cereal", "Egg Dishes"] },
  { group: "Dessert", options: ["Chill Corner", "Pepper Soup", "Salad", "Sauce", "Stater", "Steak", "Snacks"] },
  { group: "Main dish", options: ["Swallow", "Pasta", "Protein", "Rice", "Soups", "Extra"] },
];

export const BAR_CATEGORIES = [
  "Bitters", "Whiskey", "Tequila", "Vodka", "Non-alcoholic",
  "Red wines", "Brandy", "Champagne", "Soft drinks", "Canned drinks",
];

export function categoryOptionsFor(kind: "restaurant" | "bar"): { group: string; options: string[] }[] {
  return kind === "bar" ? [{ group: "Bar", options: BAR_CATEGORIES }] : RESTAURANT_CATEGORY_GROUPS;
}

export function allCategories(kind: "restaurant" | "bar"): string[] {
  return categoryOptionsFor(kind).flatMap((g) => g.options);
}
