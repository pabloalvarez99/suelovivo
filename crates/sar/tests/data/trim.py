"""Cuts an SLC annotation down to what the reader uses, to keep the fixture small.

python3 -I trim.py <annotation.xml> <out.xml>
"""
import sys
import xml.etree.ElementTree as ET

tree = ET.parse(sys.argv[1])
root = tree.getroot()


def keep(parent, names):
    for child in list(parent):
        if child.tag not in names:
            parent.remove(child)


keep(root, {"adsHeader", "generalAnnotation", "imageAnnotation", "dopplerCentroid",
            "swathTiming", "geolocationGrid"})
keep(root.find("generalAnnotation"), {"productInformation", "orbitList", "azimuthFmRateList"})
keep(root.find("imageAnnotation"), {"imageInformation"})
for estimate in root.iter("dcEstimate"):
    keep(estimate, {"azimuthTime", "t0", "dataDcPolynomial"})
# The per-line validity tables are long; two bursts are enough to test them.
bursts = root.find("swathTiming/burstList")
for burst in list(bursts)[2:]:
    bursts.remove(burst)
bursts.set("count", str(len(bursts)))
# Apache-2.0 section 4(b): a changed file says so.
root.insert(0, ET.Comment(" Modified from the original: cut down by trim.py. See NOTICE.md. "))
tree.write(sys.argv[2], encoding="UTF-8", xml_declaration=True)
