#include <iostream>
#include <string>
#include <unordered_set>

#include "axiom/matching_engine.hpp"

int main() {
    using namespace axiom;
    MatchingEngine engine;
    std::unordered_set<OrderId> order_ids;
    std::string action;
    bool injected = false;
    bool discrepancy = false;

    try {
        while (std::cin >> action) {
            if (action == "inject") { injected = true; continue; }

            OrderId id;
            if (!(std::cin >> id) || id == 0) return 2;
            if (action == "cancel") {
                if (!order_ids.contains(id)) return 2;
                static_cast<void>(engine.cancel(id));
                continue;
            }

            std::string side;
            Price price;
            Quantity quantity;
            if ((action != "limit" && action != "market") ||
                !(std::cin >> side >> price >> quantity) ||
                (side != "buy" && side != "sell") || quantity == 0 ||
                (action == "limit" && price <= 0) || !order_ids.insert(id).second) return 2;

            const auto report = engine.submit(Order{
                id, side == "buy" ? Side::Buy : Side::Sell,
                action == "limit" ? OrderType::Limit : OrderType::Market, price, quantity
            });
            // Alter the observed report in the harness only, after a real partially filled market order.
            const auto observed_canceled = injected && action == "market" && report.filled_quantity > 0
                && report.canceled_quantity > 0 ? report.canceled_quantity - 1 : report.canceled_quantity;
            if (report.filled_quantity + report.resting_quantity + observed_canceled != report.original_quantity) {
                if (observed_canceled == report.canceled_quantity) return 3;
                discrepancy = true;
            }
        }
        return discrepancy ? 7 : 0;
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
        return 2;
    }
}
