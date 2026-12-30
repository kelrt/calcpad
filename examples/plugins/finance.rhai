// Copy this file to ~/.config/calcpad/plugins/ and press "Reload plugins" in Settings.
// Every fn becomes a function in your sheets. Arguments arrive as decimal numbers.

// Monthly payment on a loan: loan(200000, 4.5, 30)
fn loan(amount, yearly_rate, years) {
    let months = years * 12.0;
    let rate = yearly_rate / 1200.0;
    if rate == 0.0 { return amount / months; }
    amount * rate / (1.0 - (1.0 + rate) ** -months)
}

// Value after compound growth: grow(1000, 7, 10)
fn grow(amount, yearly_rate, years) {
    amount * (1.0 + yearly_rate / 100.0) ** years
}
