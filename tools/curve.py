"""Works out the table in src/mouse.rs: how full a small lithium battery is at each resting voltage.

It comes from the electrode potentials of a LiCoO2/graphite cell that charges to 4.2 V, the kind small batteries are,
as published by Ramadass et al. (2004) and computed with PyBaMM (BSD-3-Clause). `pip install pybamm`, then run this.
"""
import numpy as np
import pybamm

EMPTY = 3.5  # Below this the voltage falls away and there's next to nothing left.

values = pybamm.ParameterValues("Ramadass2004")
cell = pybamm.LithiumIonParameters()
x0, x100, y100, y0 = pybamm.lithium_ion.ElectrodeSOHSolver(values, cell).get_min_max_stoichiometries()


def volts(full):
    x, y = x0 + full * (x100 - x0), y0 - full * (y0 - y100)
    plus = cell.p.prim.U(pybamm.Scalar(y), cell.T_ref)
    minus = cell.n.prim.U(pybamm.Scalar(x), cell.T_ref)
    return float(values.evaluate(plus - minus))


charge = np.linspace(0, 1, 2001)
curve = np.array([volts(c) for c in charge])
assert (np.diff(curve) > 0).all()
left = np.interp(EMPTY, curve, charge)
for percent in range(100, -1, -5):
    at = np.interp(left + percent / 100 * (1 - left), charge, curve)
    print(f"({at * 1000:.0f}, {percent}),", end=" ")
print()
