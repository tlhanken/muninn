# Habit

An agent can say which of the memories it was offered it used. The IDs go next to the record of what was shown, in `recall/`, so the order can be worked out again at any time.

- Each time a memory is offered and not used, its weight is multiplied by 0.8. Using it once takes that back.
- Each use adds one divided by the square root of its age in days, as in the base-level equation of ACT-R. The logarithm of the sum raises the weight.
- Below 0.35, which takes five times, a memory is no longer recommended. It is still found when the question asks for it.

Most programs never say what they used. If their silence counted, everything would sink, so a conversation counts only once it has reported at least once. An empty report means that nothing helped.

The numbers come from the plan and have not been tuned. With no reports the order is exactly as before, so the measured results of search still hold.
