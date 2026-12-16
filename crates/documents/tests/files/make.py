# Makes budget_old.xlsx and budget_new.xlsx as agents do it: with openpyxl, so no formula has a value in the file.
import datetime
import pathlib
import openpyxl
from openpyxl.styles import Font

here = pathlib.Path(__file__).parent
rows = [
    ["Budget for the season to August 2027"],
    ["", "Sep to Dec", "Jan to Apr", "May to Aug", "Season"],
    ["Membership fees", 26400, 26400, 26400, "=SUM(B3:D3)"],
    ["Swimming lessons", 15200, 15200, 12600, "=SUM(B4:D4)"],
    ["Sponsors and gifts", 4000, 3000, 2500, "=SUM(B5:D5)"],
    ["Money in", "=SUM(B3:B5)", "=SUM(C3:C5)", "=SUM(D3:D5)", "=SUM(B6:D6)"],
    ["Pool hire", 21600, 21600, 21600, "=SUM(B7:D7)"],
    ["Coaches", 16000, 16000, 15600, "=SUM(B8:D8)"],
    ["Everything else", 4900, 4300, 4100, "=SUM(B9:D9)"],
    ["Money out", "=SUM(B7:B9)", "=SUM(C7:C9)", "=SUM(D7:D9)", "=SUM(B10:D10)"],
    ["Left over", "=B6-B10", "=C6-C10", "=D6-D10", "=E6-E10"],
]


def make(name, change):
    book = openpyxl.Workbook()
    sheet = book.active
    sheet.title = "Season"
    for row in rows:
        sheet.append(row)
    if change:
        sheet["C7"] = "=B7*1.05"
        sheet["D7"] = "=B7*1.05"
    for row in sheet["B3:E11"]:
        for cell in row:
            cell.number_format = "#,##0"
    for cell in sheet[6] + sheet[10] + sheet[11]:
        cell.font = Font(bold=True)
    members = book.create_sheet("Members")
    members.append(["Name", "Since", "Paid", "Share"])
    members.append(["Karin", datetime.date(2019, 9, 1), 180.5, 0.125])
    members["C2"].number_format = '"€"#,##0.00'
    members["D2"].number_format = "0.0%"
    book.save(here / name)


make("budget_old.xlsx", False)
make("budget_new.xlsx", True)
